//! Le processus hôte : charge les plugins d'une chaîne, traite le son de la mémoire
//! partagée sur son propre thread, et ouvre les fenêtres d'édition sur le thread principal.
//!
//! Arguments : `<fichier de mémoire partagée> <nombre de slots>`.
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
use crate::protocol::{write_line, FromHost, PluginRef, SlotState, ToHost};
use crate::shm::{Shm, CHANNELS};

/// Durée du fondu quand un slot est contourné ou remis.
const BYPASS_FADE_SECS: f32 = 0.02;

/// La chaîne vue par le thread audio.
pub struct Chain {
    slots: Vec<Option<Processor>>,
    /// Part du son traité par chaque slot (0 = contourné, 1 = actif), pour des bascules sans clic.
    mix: Vec<f32>,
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
    pub instances: Vec<Option<Instance>>,
    modules: HashMap<PathBuf, Arc<Module>>,
    host_ctx: ComPtr<IHostApplication>,
    pub out: Out,
    /// Dernier envoi d'état par slot (pour regrouper les réglages rapprochés).
    last_state: Vec<Option<Instant>>,
}

pub fn main(args: &[String]) -> i32 {
    let (Some(path), Some(slots)) = (args.first(), args.get(1).and_then(|s| s.parse::<usize>().ok())) else {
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
    let chain = Arc::new(Mutex::new(Chain { slots: (0..slots).map(|_| None).collect(), mix: vec![0.0; slots] }));
    let out = Out(Arc::new(Mutex::new(std::io::stdout())));
    let quit = Arc::new(AtomicBool::new(false));

    let audio = {
        let (shm, chain, quit) = (shm.clone(), chain.clone(), quit.clone());
        std::thread::Builder::new().name("vst3-audio".into()).spawn(move || audio_loop(&shm, &chain, &quit)).expect("thread audio")
    };
    shm.set_ready(true);
    out.send(&FromHost::Ready);

    let host_ctx = ComWrapper::new(HostApplication { name: "MediaStar".into() })
        .to_com_ptr::<IHostApplication>()
        .expect("interface déclarée");
    let state = HostState {
        shm: shm.clone(),
        chain,
        instances: (0..slots).map(|_| None).collect(),
        modules: HashMap::new(),
        host_ctx,
        out: out.clone(),
        last_state: vec![None; slots],
    };
    crate::editor::run(state, |proxy| {
        // Commandes de l'appli, lues sur un thread à part.
        std::thread::spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<ToHost>(&line) {
                    Ok(cmd) => {
                        if proxy.send_event(crate::editor::UserEvent::Cmd(cmd)).is_err() {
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
        let proc = self.chain.lock().unwrap().slots.get_mut(slot).and_then(Option::take);
        if let Some(mut p) = proc {
            p.stop();
        }
        if let Some(i) = self.instances.get_mut(slot) {
            *i = None;
        }
        self.update_latency();
    }

    pub fn load(&mut self, slot: usize, plugin: Option<PluginRef>, state: SlotState) {
        if slot >= self.instances.len() {
            return;
        }
        self.unload(slot);
        let Some(plugin) = plugin else {
            self.out.send(&FromHost::Loaded { slot, name: String::new(), latency: 0, error: None });
            return;
        };
        crate::crash::step(&format!("chargement de « {} » ({})", plugin.name, plugin.path));
        let result = self.module(Path::new(&plugin.path)).and_then(|m| {
            let sr = self.shm.sample_rate().max(8000) as f64;
            let block = (self.shm.max_block() as usize).clamp(32, 8192);
            Instance::create(m, &plugin.cid, &plugin.name, &self.host_unknown(), sr, block)
        });
        match result {
            Ok((inst, proc, latency)) => {
                crate::crash::step(&format!("réglages de « {} »", plugin.name));
                inst.set_state(&state);
                crate::crash::step("");
                let name = inst.name.clone();
                self.instances[slot] = Some(inst);
                {
                    let mut c = self.chain.lock().unwrap();
                    c.slots[slot] = Some(proc);
                    // Un plugin qui arrive monte en fondu.
                    c.mix[slot] = 0.0;
                }
                self.update_latency();
                self.out.send(&FromHost::Loaded { slot, name, latency, error: None });
            }
            Err(e) => {
                self.out.send(&FromHost::Loaded { slot, name: plugin.name.clone(), latency: 0, error: Some(e) });
            }
        }
    }

    fn update_latency(&self) {
        let total: u32 = self.instances.iter().flatten().map(|i| i.latency()).sum();
        self.shm.set_latency(total);
    }

    /// Travail régulier du thread principal : états à renvoyer, valeurs vers les interfaces.
    pub fn tick(&mut self) {
        let now = Instant::now();
        for slot in 0..self.instances.len() {
            let Some(inst) = &self.instances[slot] else { continue };
            inst.forward_output_values();
            let restart = inst.edit.restart.swap(0, Ordering::AcqRel);
            if restart & 8 != 0 {
                // Latence changée.
                self.update_latency();
            }
            let recent = self.last_state[slot].is_some_and(|t| now.duration_since(t) < Duration::from_millis(300));
            if !recent && inst.edit.dirty.swap(false, Ordering::AcqRel) {
                let state = inst.state();
                self.last_state[slot] = Some(now);
                self.out.send(&FromHost::State { slot, state });
            }
        }
    }

    /// Envoie l'état d'un slot tout de suite (fermeture de sa fenêtre).
    pub fn flush_state(&mut self, slot: usize) {
        if let Some(inst) = self.instances.get(slot).and_then(Option::as_ref) {
            inst.edit.dirty.store(false, Ordering::Release);
            self.out.send(&FromHost::State { slot, state: inst.state() });
        }
    }

    /// Libère tous les plugins (avant de quitter).
    pub fn shutdown(&mut self) {
        for slot in 0..self.instances.len() {
            self.unload(slot);
        }
    }
}

fn audio_loop(shm: &Shm, chain: &Mutex<Chain>, quit: &AtomicBool) {
    let max = (shm.max_block() as usize).clamp(32, 8192);
    let sr = shm.sample_rate().max(8000) as f32;
    let step = 1.0 / (BYPASS_FADE_SECS * sr);
    let mut inter = vec![0.0f32; max * CHANNELS];
    let (mut l, mut r) = (vec![0.0f32; max], vec![0.0f32; max]);
    let (mut dl, mut dr) = (vec![0.0f32; max], vec![0.0f32; max]);
    let mut idle_since = Instant::now();
    while !quit.load(Ordering::Acquire) {
        shm.beat();
        let n = shm.input_available().min(max).min(shm.output_space());
        if n == 0 {
            // Attente courte au début, plus longue quand rien n'arrive depuis un moment.
            let idle = idle_since.elapsed();
            std::thread::sleep(if idle < Duration::from_millis(50) { Duration::from_micros(250) } else { Duration::from_millis(1) });
            continue;
        }
        idle_since = Instant::now();
        let buf = &mut inter[..n * CHANNELS];
        shm.read_input(buf);
        for i in 0..n {
            l[i] = buf[i * 2];
            r[i] = buf[i * 2 + 1];
        }
        {
            let mut c = chain.lock().unwrap();
            let bypass = shm.bypass();
            let Chain { slots, mix } = &mut *c;
            for (i, p) in slots.iter_mut().enumerate() {
                let Some(p) = p else { continue };
                let target = if bypass & (1 << i) == 0 { 1.0 } else { 0.0 };
                let m = &mut mix[i];
                if *m == 0.0 && target == 0.0 {
                    continue;
                }
                if *m == 1.0 && target == 1.0 {
                    p.process(&mut l[..n], &mut r[..n]);
                    continue;
                }
                // Bascule en cours : mélange du son direct et du son traité.
                dl[..n].copy_from_slice(&l[..n]);
                dr[..n].copy_from_slice(&r[..n]);
                p.process(&mut l[..n], &mut r[..n]);
                for f in 0..n {
                    *m = if target > *m { (*m + step).min(1.0) } else { (*m - step).max(0.0) };
                    l[f] = dl[f] + (l[f] - dl[f]) * *m;
                    r[f] = dr[f] + (r[f] - dr[f]) * *m;
                }
            }
        }
        for i in 0..n {
            buf[i * 2] = l[i];
            buf[i * 2 + 1] = r[i];
        }
        shm.write_output(buf);
    }
}
