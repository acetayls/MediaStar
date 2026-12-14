//! Côté appli : lancer et surveiller un hôte de plugins, et lui faire traiter le son.

use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::protocol::{write_line, FromHost, ToHost};
use crate::shm::{Shm, CHANNELS};

/// Durée du fondu du son direct vers le son traité, quand l'hôte devient prêt.
const WET_FADE_SECS: f32 = 0.05;
/// Retard continu de l'hôte au-delà duquel on le déclare bloqué.
const STALL_SECS: f32 = 0.5;

/// Le lien audio entre l'appli et un hôte, partagé avec le thread audio.
pub struct PlugLink {
    shm: Shm,
    /// Hôte tombé ou arrêté : le thread audio passe en son direct.
    dead: AtomicBool,
    /// Hôte en retard depuis trop longtemps (posé par le thread audio).
    stalled: AtomicBool,
    /// Le son du module passe-t-il en ce moment par les plugins ? (pour l'interface)
    wet: AtomicBool,
    /// Blocs rendus en son direct faute de son traité à temps.
    late_blocks: AtomicU64,
    /// Retard ajouté par l'aller-retour, en images (pour l'interface).
    latency: AtomicU32,
}

impl PlugLink {
    pub fn is_wet(&self) -> bool {
        self.wet.load(Ordering::Relaxed)
    }

    pub fn late_blocks(&self) -> u64 {
        self.late_blocks.load(Ordering::Relaxed)
    }

    /// Retard total ajouté : aller-retour plus latence propre des plugins, en images.
    pub fn latency(&self) -> u32 {
        self.latency.load(Ordering::Relaxed) + self.shm.latency()
    }

    pub fn set_bypass(&self, mask: u32) {
        self.shm.set_bypass(mask);
    }

    /// (temps de traitement de l'hôte en ns, images traitées) depuis son lancement.
    pub fn work(&self) -> (u64, u64) {
        self.shm.work()
    }

    /// Pic de charge de l'hôte depuis le dernier appel (1 = tout le temps réel).
    pub fn take_peak_load(&self) -> f32 {
        self.shm.take_peak_load()
    }

    fn is_usable(&self) -> bool {
        !self.dead.load(Ordering::Acquire) && self.shm.is_ready()
    }
}

/// Bout audio d'un lien, possédé par le thread audio. Jamais bloquant, n'alloue pas après
/// le premier bloc (sauf bloc plus grand que tous les précédents).
pub struct PlugPort {
    link: Arc<PlugLink>,
    scratch: Vec<f32>,
    /// Images à envoyer : bus du module puis voies de clips (voir `shm`).
    frame: Vec<f32>,
    /// Son direct des voies de clips (repli si le son traité manque).
    dry: Vec<f32>,
    lanes_used: bool,
    primed: bool,
    /// Part du son traité dans la sortie (0 = direct, 1 = traité).
    wet: f32,
    late_frames: usize,
    target: usize,
    sample_rate: f32,
}

impl PlugPort {
    pub fn new(link: Arc<PlugLink>, sample_rate: u32) -> Self {
        Self {
            link,
            scratch: Vec::new(),
            frame: Vec::new(),
            dry: Vec::new(),
            lanes_used: false,
            primed: false,
            wet: 0.0,
            late_frames: 0,
            target: 0,
            sample_rate: sample_rate.max(1) as f32,
        }
    }

    /// Voies de clips disponibles.
    pub fn lanes(&self) -> usize {
        self.link.shm.lanes()
    }

    /// Ajoute `src` (stéréo entrelacé, même longueur que le prochain bus) à la voie `lane`,
    /// pour la chaîne de plugins de clip `chain` (non nulle). À appeler avant `process`.
    pub fn add_lane(&mut self, lane: usize, src: &[f32], chain: u32) {
        let stride = self.link.shm.stride();
        let n = src.len() / CHANNELS;
        if lane >= self.lanes() || n == 0 {
            return;
        }
        if self.frame.len() < n * stride {
            self.frame.resize(n * stride, 0.0);
        }
        if self.dry.len() < src.len() {
            self.dry.resize(src.len(), 0.0);
        }
        let tag = f32::from_bits(chain);
        let off = CHANNELS + lane * (CHANNELS + 1);
        for f in 0..n {
            let i = f * stride + off;
            self.frame[i] += src[f * 2];
            self.frame[i + 1] += src[f * 2 + 1];
            self.frame[i + 2] = tag;
            self.dry[f * 2] += src[f * 2];
            self.dry[f * 2 + 1] += src[f * 2 + 1];
        }
        self.lanes_used = true;
    }

    /// Remet les voies de clips à zéro après un bloc.
    fn clear_lanes(&mut self, n: usize) {
        if self.lanes_used {
            let stride = self.link.shm.stride();
            self.frame[..n * stride].fill(0.0);
            self.dry[..n * CHANNELS].fill(0.0);
            self.lanes_used = false;
        }
    }

    pub fn link(&self) -> &Arc<PlugLink> {
        &self.link
    }

    /// Fait passer `bus` (stéréo entrelacé) et les voies de clips ajoutées par `add_lane`
    /// par l'hôte : `bus` reçoit le tout traité. Si le son traité n'est pas là à temps,
    /// `bus` reçoit le son direct (bus et voies mélangés).
    pub fn process(&mut self, bus: &mut [f32]) {
        let n = bus.len() / CHANNELS;
        if n == 0 {
            return;
        }
        let stride = self.link.shm.stride();
        if self.frame.len() < n * stride {
            self.frame.resize(n * stride, 0.0);
        }
        for f in 0..n {
            self.frame[f * stride] = bus[f * 2];
            self.frame[f * stride + 1] = bus[f * 2 + 1];
        }
        if self.lanes_used {
            bus.iter_mut().zip(&self.dry).for_each(|(b, d)| *b += *d);
        }
        if !self.link.is_usable() {
            self.clear_lanes(n);
            self.fall_back(bus);
            return;
        }
        // Copie du lien (sans allocation) : `self` reste libre pendant qu'on lit la mémoire.
        let link = self.link.clone();
        let shm = &link.shm;
        if !self.primed {
            // Avance de deux blocs : l'hôte a un bloc entier pour traiter le suivant.
            self.target = (2 * n).max(256).min(shm.capacity() / 2);
            self.scratch.clear();
            self.scratch
                .resize((self.target * stride).max(bus.len()), 0.0);
            if !shm.push_input(&self.scratch[..self.target * stride]) {
                self.clear_lanes(n);
                self.fall_back(bus);
                return;
            }
            self.link
                .latency
                .store(self.target as u32, Ordering::Relaxed);
            self.primed = true;
        }
        if self.scratch.len() < bus.len() {
            self.scratch.resize(bus.len(), 0.0);
        }
        let got = shm.pop_output(&mut self.scratch[..bus.len()]);
        if !shm.push_input(&self.frame[..n * stride]) {
            // File pleine : l'hôte ne lit plus.
            self.late_frames += n;
        }
        self.clear_lanes(n);
        if got {
            self.late_frames = 0;
            // Après un retard, l'hôte rattrape : on ne garde que l'avance voulue.
            let extra = shm.output_available().saturating_sub(self.target);
            if extra > n {
                shm.skip_output(extra - n);
            }
            let wet = &self.scratch[..bus.len()];
            if self.wet >= 1.0 {
                bus.copy_from_slice(wet);
            } else {
                let step = 1.0 / (WET_FADE_SECS * self.sample_rate);
                for f in 0..n {
                    self.wet = (self.wet + step).min(1.0);
                    for c in 0..CHANNELS {
                        let i = f * CHANNELS + c;
                        bus[i] += (wet[i] - bus[i]) * self.wet;
                    }
                }
            }
            self.link.wet.store(true, Ordering::Relaxed);
        } else {
            self.late_frames += n;
            // Seuls comptent les trous dans un son déjà traité (pas l'attente du démarrage).
            if self.wet > 0.0 {
                self.link.late_blocks.fetch_add(1, Ordering::Relaxed);
            }
            if self.late_frames as f32 > STALL_SECS * self.sample_rate {
                self.link.stalled.store(true, Ordering::Release);
            }
            self.fall_back(bus);
        }
    }

    /// Son direct. S'il remplace du son traité, il remonte en fondu court (pas de clic).
    fn fall_back(&mut self, bus: &mut [f32]) {
        if self.wet > 0.0 {
            let n = bus.len() / CHANNELS;
            let len = n.clamp(1, 256);
            for f in 0..len {
                let g = f as f32 / len as f32;
                for c in 0..CHANNELS {
                    bus[f * CHANNELS + c] *= g;
                }
            }
            self.wet = 0.0;
        }
        self.link.wet.store(false, Ordering::Relaxed);
    }
}

/// Rappel d'un hôte vers l'appli (voir `PluginHost::spawn`).
pub type Notify = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// État d'un hôte vu par l'appli.
#[derive(Debug, Clone, PartialEq)]
pub enum Health {
    Starting,
    Running,
    /// L'hôte est tombé, bloqué, ou n'a pas démarré : raison pour le journal.
    Dead(String),
}

/// Un processus hôte lancé par l'appli.
pub struct PluginHost {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<FromHost>,
    link: Arc<PlugLink>,
    started: Instant,
    ready: bool,
    beat: (u64, Instant),
    dead: Option<String>,
}

impl PluginHost {
    /// Lance `exe --vst3-host` pour une chaîne de `slots` plugins de module, avec `lanes`
    /// voies de clips (chacune traitée par la chaîne de plugins du clip qui y joue).
    ///
    /// `notify` est appelé depuis un autre thread, sans attendre `poll` : avec `Some(ligne)`
    /// pour chaque ligne d'erreur de l'hôte (à écrire au journal tout de suite, même si
    /// l'appli ne se redessine pas), avec `None` quand un message arrive ou que l'hôte s'arrête
    /// (l'appli doit alors appeler `poll` et `health`).
    pub fn spawn(
        exe: &Path,
        tag: &str,
        slots: usize,
        lanes: usize,
        sample_rate: u32,
        max_block: u32,
        notify: Notify,
    ) -> io::Result<Self> {
        let capacity = (max_block as usize * 4).max(16384);
        let shm = Shm::create(tag, capacity, lanes, sample_rate, max_block)?;
        let mut cmd = Command::new(exe);
        cmd.arg(crate::HOST_ARG)
            .arg(shm.path())
            .arg(slots.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Pas de console, et priorité haute : l'hôte fait du son en direct.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const HIGH_PRIORITY_CLASS: u32 = 0x0000_0080;
            cmd.creation_flags(CREATE_NO_WINDOW | HIGH_PRIORITY_CLASS);
        }
        let mut child = cmd.spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("sortie de l'hôte"))?;
        let stdin = child.stdin.take();
        let stderr = child.stderr.take();
        let (tx, rx) = std::sync::mpsc::channel();
        // Sortie d'erreur de l'hôte (cause d'un plantage) : vers le journal de l'appli.
        if let Some(err) = stderr {
            let notify = notify.clone();
            std::thread::Builder::new()
                .name(format!("vst3-{tag}-err"))
                .spawn(move || {
                    for line in BufReader::new(err).lines() {
                        let Ok(line) = line else { break };
                        if !line.trim().is_empty() {
                            notify(Some(&line));
                        }
                    }
                })?;
        }
        std::thread::Builder::new()
            .name(format!("vst3-{tag}"))
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    if let Ok(msg) = serde_json::from_str::<FromHost>(&line) {
                        if tx.send(msg).is_err() {
                            return;
                        }
                        notify(None);
                    }
                }
                // Hôte arrêté (ou planté) : l'appli doit le voir sans attendre.
                drop(tx);
                notify(None);
            })?;
        let link = Arc::new(PlugLink {
            shm,
            dead: AtomicBool::new(false),
            stalled: AtomicBool::new(false),
            wet: AtomicBool::new(false),
            late_blocks: AtomicU64::new(0),
            latency: AtomicU32::new(0),
        });
        Ok(Self {
            child,
            stdin,
            rx,
            link,
            started: Instant::now(),
            ready: false,
            beat: (0, Instant::now()),
            dead: None,
        })
    }

    pub fn link(&self) -> Arc<PlugLink> {
        self.link.clone()
    }

    /// Autorise l'hôte à passer ses fenêtres au premier plan (Windows ne le permet qu'au
    /// processus qui a la main). À appeler juste avant `OpenEditor`.
    pub fn allow_foreground(&self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(self.child.id());
        }
    }

    /// Identifiant système du processus hôte.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn send(&mut self, cmd: &ToHost) -> bool {
        match self.stdin.as_mut() {
            Some(s) => write_line(s, cmd).is_ok(),
            None => false,
        }
    }

    /// Messages reçus depuis le dernier appel.
    pub fn poll(&mut self) -> Vec<FromHost> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(m) => {
                    if matches!(m, FromHost::Ready) {
                        self.ready = true;
                    }
                    out.push(m);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.dead.is_none() {
                        self.mark_dead("l'hôte s'est arrêté".into());
                    }
                    break;
                }
            }
        }
        out
    }

    fn mark_dead(&mut self, why: String) {
        self.link.dead.store(true, Ordering::Release);
        self.dead = Some(why);
    }

    /// Vérifie que l'hôte tourne encore et suit le son. À appeler régulièrement.
    pub fn health(&mut self) -> Health {
        if let Some(why) = &self.dead {
            return Health::Dead(why.clone());
        }
        if let Ok(Some(status)) = self.child.try_wait() {
            self.mark_dead(format!("l'hôte s'est arrêté ({status})"));
            return self.health();
        }
        if self.link.stalled.load(Ordering::Acquire) {
            let _ = self.child.kill();
            self.mark_dead("l'hôte ne répondait plus à temps".into());
            return self.health();
        }
        if !self.ready && self.link.shm.is_ready() {
            self.ready = true;
        }
        let beat = self.link.shm.host_beat();
        let now = Instant::now();
        if beat != self.beat.0 {
            self.beat = (beat, now);
        } else if self.ready && now.duration_since(self.beat.1) > Duration::from_secs(2) {
            let _ = self.child.kill();
            self.mark_dead("l'hôte est bloqué".into());
            return self.health();
        }
        if !self.ready {
            if self.started.elapsed() > Duration::from_secs(10) {
                let _ = self.child.kill();
                self.mark_dead("l'hôte n'a pas démarré".into());
                return self.health();
            }
            return Health::Starting;
        }
        Health::Running
    }

    /// Demande à l'hôte de s'arrêter, sans attendre (le lien passe en son direct).
    pub fn request_stop(&mut self) {
        self.link.dead.store(true, Ordering::Release);
        let _ = self.send(&ToHost::Quit);
        // Fermer l'entrée suffit à arrêter un hôte qui n'a pas lu `Quit`.
        self.stdin = None;
    }

    /// Arrête l'hôte (le lien passe tout de suite en son direct), au plus 1,5 s d'attente.
    pub fn stop(&mut self) {
        self.request_stop();
        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            self.stop();
        }
    }
}
