//! Le processus hôte : charge les plugins d'une chaîne, traite le son de la mémoire
//! partagée sur son propre thread, et ouvre les fenêtres d'édition sur le thread principal.
//!
//! Arguments : `<fichier de mémoire partagée> <nombre de slots du module>`.
//!
//! Le son de chaque voie de clip passe d'abord par la chaîne de plugins de son clip (chargée
//! d'avance, une par clip qui a des plugins), s'ajoute au bus du module, puis le tout passe
//! par les plugins du module : un seul aller-retour, donc un seul retard.
//! Il s'arrête quand l'appli ferme son entrée standard (fermeture ou plantage de l'appli).

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vst3::Steinberg::FUnknown;
use vst3::Steinberg::Vst::IHostApplication;
use vst3::{ComPtr, ComWrapper};

use crate::com::HostApplication;
use crate::module::Module;
use crate::plugin::{Instance, Processor};
use crate::protocol::{
    clip_of_slot, write_line, FromHost, PluginRef, SlotState, ToHost, CLIP_SLOTS,
};
use crate::shm::{Shm, CHANNELS};

/// Durée du fondu quand un slot est contourné ou remis.
const BYPASS_FADE_SECS: f32 = 0.02;

/// Après son dernier son, une chaîne de clip continue d'être traitée (queue de réverb,
/// échos) jusqu'à ce silence…
const RING_SILENCE: f32 = 1e-5;
const RING_QUIET_SECS: f32 = 0.5;
/// … et au plus ce temps.
const RING_MAX_SECS: f32 = 30.0;

/// Les chaînes vues par le thread audio.
pub struct Chain {
    slots: Vec<Option<Processor>>,
    /// Part du son traité par chaque slot (0 = contourné, 1 = actif), pour des bascules sans clic.
    mix: Vec<f32>,
    /// Chaînes des clips, par numéro de chaîne.
    clips: HashMap<u32, ClipChain>,
}

/// Chaîne de plugins d'un clip, avec son tampon de mixage.
struct ClipChain {
    procs: [Option<Processor>; CLIP_SLOTS],
    mix: [f32; CLIP_SLOTS],
    bypass: [bool; CLIP_SLOTS],
    l: Vec<f32>,
    r: Vec<f32>,
    /// Encore traitée après son dernier son (queue des effets).
    ringing: bool,
    quiet: usize,
    idle: usize,
}

impl ClipChain {
    fn new(max: usize) -> Self {
        Self {
            procs: Default::default(),
            mix: [0.0; CLIP_SLOTS],
            bypass: [false; CLIP_SLOTS],
            l: vec![0.0; max],
            r: vec![0.0; max],
            ringing: false,
            quiet: 0,
            idle: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.procs.iter().all(Option::is_none) && !self.bypass.iter().any(|b| *b)
    }
}

/// Fait passer `l`/`r` par un plugin, en fondu quand il est contourné ou remis.
#[allow(clippy::too_many_arguments)]
fn run_slot(
    p: &mut Processor,
    m: &mut f32,
    active: bool,
    step: f32,
    l: &mut [f32],
    r: &mut [f32],
    dl: &mut [f32],
    dr: &mut [f32],
) {
    let n = l.len();
    let target = if active { 1.0 } else { 0.0 };
    if *m == 0.0 && target == 0.0 {
        return;
    }
    if *m == 1.0 && target == 1.0 {
        p.process(l, r);
        return;
    }
    // Bascule en cours : mélange du son direct et du son traité.
    dl[..n].copy_from_slice(l);
    dr[..n].copy_from_slice(r);
    p.process(l, r);
    for f in 0..n {
        *m = if target > *m {
            (*m + step).min(1.0)
        } else {
            (*m - step).max(0.0)
        };
        l[f] = dl[f] + (l[f] - dl[f]) * *m;
        r[f] = dr[f] + (r[f] - dr[f]) * *m;
    }
}

/// Sortie vers l'appli, partagée entre threads.
#[derive(Clone)]
pub struct Out(Arc<Mutex<std::io::Stdout>>);

impl Out {
    pub fn send(&self, msg: &FromHost) {
        if let Ok(mut o) = self.0.lock() {
            let _ = write_line(&mut *o, msg);
        }
    }
}

/// État du thread principal de l'hôte.
pub struct HostState {
    pub shm: Arc<Shm>,
    pub chain: Arc<Mutex<Chain>>,
    /// Plugins chargés, par slot (ceux du module d'abord, puis ceux des clips).
    pub instances: HashMap<usize, Instance>,
    module_slots: usize,
    modules: HashMap<PathBuf, Arc<Module>>,
    host_ctx: ComPtr<IHostApplication>,
    pub out: Out,
    /// Dernier envoi d'état par slot (pour regrouper les réglages rapprochés).
    last_state: HashMap<usize, Instant>,
}

pub fn main(args: &[String]) -> i32 {
    let (Some(path), Some(slots)) = (
        args.first(),
        args.get(1).and_then(|s| s.parse::<usize>().ok()),
    ) else {
        eprintln!("usage : --vst3-host <mémoire partagée> <slots>");
        return 2;
    };
    crate::crash::install();
    let shm = match Shm::open(Path::new(path)) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("mémoire partagée : {e}");
            return 3;
        }
    };
    #[cfg(windows)]
    unsafe {
        // Réveils à la milliseconde près pour la boucle audio.
        windows_sys::Win32::Media::timeBeginPeriod(1);
        // COM et OLE prêts avant le premier plugin (fenêtres, glisser-déposer, Direct2D…),
        // comme dans un logiciel audio classique.
        windows_sys::Win32::System::Ole::OleInitialize(std::ptr::null());
    }
    let slots = slots.clamp(1, 32);
    let chain = Arc::new(Mutex::new(Chain {
        slots: (0..slots).map(|_| None).collect(),
        mix: vec![0.0; slots],
        clips: HashMap::new(),
    }));
    let out = Out(Arc::new(Mutex::new(std::io::stdout())));
    let quit = Arc::new(AtomicBool::new(false));

    let audio = {
        let (shm, chain, quit) = (shm.clone(), chain.clone(), quit.clone());
        std::thread::Builder::new()
            .name("vst3-audio".into())
            .spawn(move || audio_loop(&shm, &chain, &quit))
            .expect("thread audio")
    };
    shm.set_ready(true);
    out.send(&FromHost::Ready);

    let host_ctx = ComWrapper::new(HostApplication {
        name: "MediaStar".into(),
    })
    .to_com_ptr::<IHostApplication>()
    .expect("interface déclarée");
    let state = HostState {
        shm: shm.clone(),
        chain,
        instances: HashMap::new(),
        module_slots: slots,
        modules: HashMap::new(),
        host_ctx,
        out: out.clone(),
        last_state: HashMap::new(),
    };
    crate::editor::run(state, |proxy| {
        // Commandes de l'appli, lues sur un thread à part.
        std::thread::spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<ToHost>(&line) {
                    Ok(cmd) => {
                        if proxy
                            .send_event(crate::editor::UserEvent::Cmd(cmd))
                            .is_err()
                        {
                            return;
                        }
                    }
                    Err(e) => eprintln!("commande illisible : {e}"),
                }
            }
            // Entrée fermée : l'appli est partie.
            let _ = proxy.send_event(crate::editor::UserEvent::Quit);
        });
    });
    quit.store(true, Ordering::Release);
    let _ = audio.join();
    let _ = std::io::stdout().flush();
    0
}

impl HostState {
    fn module(&mut self, path: &Path) -> Result<Arc<Module>, String> {
        if let Some(m) = self.modules.get(path) {
            return Ok(m.clone());
        }
        let m = Arc::new(Module::load(path)?);
        self.modules.insert(path.to_path_buf(), m.clone());
        Ok(m)
    }

    fn host_unknown(&self) -> ComPtr<FUnknown> {
        self.host_ctx.clone().upcast::<FUnknown>()
    }

    /// Retire le plugin d'un slot (le thread audio ne le voit plus avant qu'on le libère).
    pub fn unload(&mut self, slot: usize) {
        let proc = {
            let mut c = self.chain.lock().unwrap();
            match clip_of_slot(self.module_slots, slot) {
                None => c.slots.get_mut(slot).and_then(Option::take),
                Some((chain, j)) => {
                    let p = c.clips.get_mut(&chain).and_then(|cc| cc.procs[j].take());
                    if c.clips.get(&chain).is_some_and(ClipChain::is_empty) {
                        c.clips.remove(&chain);
                    }
                    p
                }
            }
        };
        if let Some(mut p) = proc {
            p.stop();
        }
        self.instances.remove(&slot);
        self.update_latency();
    }

    /// Contourne (ou remet) un slot de clip.
    pub fn set_bypass(&mut self, slot: usize, bypass: bool) {
        let Some((chain, j)) = clip_of_slot(self.module_slots, slot) else {
            return;
        };
        let max = (self.shm.max_block() as usize).clamp(32, 8192);
        let mut c = self.chain.lock().unwrap();
        c.clips
            .entry(chain)
            .or_insert_with(|| ClipChain::new(max))
            .bypass[j] = bypass;
        if c.clips.get(&chain).is_some_and(ClipChain::is_empty) {
            c.clips.remove(&chain);
        }
    }

    pub fn load(&mut self, slot: usize, plugin: Option<PluginRef>, state: SlotState) {
        // Au plus 4096 chaînes de clips : un numéro aberrant ne doit rien allouer d'énorme.
        if slot >= self.module_slots + 4096 * CLIP_SLOTS {
            return;
        }
        self.unload(slot);
        let Some(plugin) = plugin else {
            self.out.send(&FromHost::Loaded {
                slot,
                name: String::new(),
                latency: 0,
                error: None,
            });
            return;
        };
        crate::crash::step(&format!(
            "chargement de « {} » ({})",
            plugin.name, plugin.path
        ));
        let result = self.module(Path::new(&plugin.path)).and_then(|m| {
            let sr = self.shm.sample_rate().max(8000) as f64;
            let block = (self.shm.max_block() as usize).clamp(32, 8192);
            Instance::create(
                m,
                &plugin.cid,
                &plugin.name,
                &self.host_unknown(),
                sr,
                block,
            )
        });
        match result {
            Ok((inst, proc, latency)) => {
                crate::crash::step(&format!("réglages de « {} »", plugin.name));
                inst.set_state(&state);
                crate::crash::step("");
                let name = inst.name.clone();
                self.instances.insert(slot, inst);
                {
                    let max = (self.shm.max_block() as usize).clamp(32, 8192);
                    let mut c = self.chain.lock().unwrap();
                    // Un plugin qui arrive monte en fondu.
                    match clip_of_slot(self.module_slots, slot) {
                        None => {
                            c.slots[slot] = Some(proc);
                            c.mix[slot] = 0.0;
                        }
                        Some((chain, j)) => {
                            let cc = c.clips.entry(chain).or_insert_with(|| ClipChain::new(max));
                            cc.procs[j] = Some(proc);
                            cc.mix[j] = 0.0;
                        }
                    }
                }
                self.update_latency();
                self.out.send(&FromHost::Loaded {
                    slot,
                    name,
                    latency,
                    error: None,
                });
            }
            Err(e) => {
                self.out.send(&FromHost::Loaded {
                    slot,
                    name: plugin.name.clone(),
                    latency: 0,
                    error: Some(e),
                });
            }
        }
    }

    /// Latence des plugins du module (celle des clips n'est pas annoncée).
    fn update_latency(&self) {
        let total: u32 = self
            .instances
            .iter()
            .filter(|(s, _)| **s < self.module_slots)
            .map(|(_, i)| i.latency())
            .sum();
        self.shm.set_latency(total);
    }

    /// Travail régulier du thread principal : états à renvoyer, valeurs vers les interfaces.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let mut latency_changed = false;
        for (&slot, inst) in &self.instances {
            inst.forward_output_values();
            let restart = inst.edit.restart.swap(0, Ordering::AcqRel);
            // Latence changée.
            latency_changed |= restart & 8 != 0;
            let recent = self
                .last_state
                .get(&slot)
                .is_some_and(|t| now.duration_since(*t) < Duration::from_millis(300));
            if !recent && inst.edit.dirty.swap(false, Ordering::AcqRel) {
                let state = inst.state();
                self.last_state.insert(slot, now);
                self.out.send(&FromHost::State { slot, state });
            }
        }
        if latency_changed {
            self.update_latency();
        }
    }

    /// Envoie l'état d'un slot tout de suite (fermeture de sa fenêtre).
    pub fn flush_state(&mut self, slot: usize) {
        if let Some(inst) = self.instances.get(&slot) {
            inst.edit.dirty.store(false, Ordering::Release);
            self.out.send(&FromHost::State {
                slot,
                state: inst.state(),
            });
        }
    }

    /// Libère tous les plugins (avant de quitter).
    pub fn shutdown(&mut self) {
        let slots: Vec<usize> = self.instances.keys().copied().collect();
        for slot in slots {
            self.unload(slot);
        }
    }
}

fn audio_loop(shm: &Shm, chain: &Mutex<Chain>, quit: &AtomicBool) {
    let max = (shm.max_block() as usize).clamp(32, 8192);
    let sr = shm.sample_rate().max(8000) as f32;
    let step = 1.0 / (BYPASS_FADE_SECS * sr);
    let (stride, lanes) = (shm.stride(), shm.lanes());
    let quiet_frames = (RING_QUIET_SECS * sr) as usize;
    let ring_frames = (RING_MAX_SECS * sr) as usize;
    let mut inter = vec![0.0f32; max * stride];
    let (mut l, mut r) = (vec![0.0f32; max], vec![0.0f32; max]);
    let (mut dl, mut dr) = (vec![0.0f32; max], vec![0.0f32; max]);
    let mut idle_since = Instant::now();
    // Pic de charge mesuré par fenêtres de 50 ms (un petit passage isolé ne dit rien).
    let window = (sr / 20.0) as usize;
    let (mut win_ns, mut win_frames) = (0u64, 0usize);
    while !quit.load(Ordering::Acquire) {
        shm.beat();
        let n = shm.input_available().min(max).min(shm.output_space());
        if n == 0 {
            // Attente courte au début, plus longue quand rien n'arrive depuis un moment.
            let idle = idle_since.elapsed();
            std::thread::sleep(if idle < Duration::from_millis(50) {
                Duration::from_micros(250)
            } else {
                Duration::from_millis(1)
            });
            continue;
        }
        idle_since = Instant::now();
        let started = Instant::now();
        let buf = &mut inter[..n * stride];
        shm.read_input(buf);
        for i in 0..n {
            l[i] = buf[i * stride];
            r[i] = buf[i * stride + 1];
        }
        {
            let mut c = chain.lock().unwrap();
            let bypass = shm.bypass();
            let Chain { slots, mix, clips } = &mut *c;

            // Voies de clips : chacune rejoint le tampon de sa chaîne (son direct si la
            // chaîne n'est pas chargée), puis chaque chaîne est traitée une fois.
            for cc in clips.values_mut() {
                cc.l[..n].fill(0.0);
                cc.r[..n].fill(0.0);
            }
            let mut fed: u64 = 0;
            let mut fed_chains: [u32; 64] = [0; 64];
            for lane in 0..lanes {
                let off = CHANNELS + lane * (CHANNELS + 1);
                let mut last: Option<(u32, bool)> = None;
                for f in 0..n {
                    let i = f * stride + off;
                    let tag = buf[i + 2].to_bits();
                    if tag == 0 {
                        continue;
                    }
                    let (a, b) = (buf[i], buf[i + 1]);
                    let known = match last {
                        Some((t, k)) if t == tag => k,
                        _ => {
                            let k = clips
                                .get(&tag)
                                .is_some_and(|cc| cc.procs.iter().any(Option::is_some));
                            last = Some((tag, k));
                            if k && (fed as usize) < fed_chains.len()
                                && !fed_chains[..fed as usize].contains(&tag)
                            {
                                fed_chains[fed as usize] = tag;
                                fed += 1;
                            }
                            k
                        }
                    };
                    match clips.get_mut(&tag).filter(|_| known) {
                        Some(cc) => {
                            cc.l[f] += a;
                            cc.r[f] += b;
                        }
                        None => {
                            l[f] += a;
                            r[f] += b;
                        }
                    }
                }
            }
            for (tag, cc) in clips.iter_mut() {
                let got = fed_chains[..fed as usize].contains(tag);
                if got {
                    cc.ringing = true;
                    cc.quiet = 0;
                    cc.idle = 0;
                } else if !cc.ringing {
                    continue;
                }
                let ClipChain {
                    procs,
                    mix: cmix,
                    bypass: cbyp,
                    l: cl,
                    r: cr,
                    ringing,
                    quiet,
                    idle,
                } = cc;
                for j in 0..CLIP_SLOTS {
                    if let Some(p) = procs[j].as_mut() {
                        run_slot(
                            p,
                            &mut cmix[j],
                            !cbyp[j],
                            step,
                            &mut cl[..n],
                            &mut cr[..n],
                            &mut dl,
                            &mut dr,
                        );
                    }
                }
                let mut peak = 0f32;
                for f in 0..n {
                    l[f] += cl[f];
                    r[f] += cr[f];
                    peak = peak.max(cl[f].abs()).max(cr[f].abs());
                }
                if !got {
                    *idle += n;
                    *quiet = if peak < RING_SILENCE { *quiet + n } else { 0 };
                    if *quiet > quiet_frames || *idle > ring_frames {
                        *ringing = false;
                    }
                }
            }

            // Puis les plugins du module.
            for (i, p) in slots.iter_mut().enumerate() {
                let Some(p) = p else { continue };
                run_slot(
                    p,
                    &mut mix[i],
                    bypass & (1 << i) == 0,
                    step,
                    &mut l[..n],
                    &mut r[..n],
                    &mut dl,
                    &mut dr,
                );
            }
        }
        let out = &mut inter[..n * CHANNELS];
        for i in 0..n {
            out[i * 2] = l[i];
            out[i * 2 + 1] = r[i];
        }
        shm.write_output(out);
        let ns = started.elapsed().as_nanos() as u64;
        shm.add_work(ns, n);
        win_ns += ns;
        win_frames += n;
        if win_frames >= window {
            shm.note_load((win_ns as f64 / (win_frames as f64 / sr as f64 * 1e9)) as f32);
            (win_ns, win_frames) = (0, 0);
        }
    }
}
