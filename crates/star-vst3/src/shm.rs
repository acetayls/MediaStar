//! Mémoire partagée entre l'appli et un hôte : deux files circulaires de son entrelacé
//! (aller : appli → hôte, retour : hôte → appli), un seul écrivain et un seul lecteur chacune,
//! sans verrou. Les compteurs sont en images depuis l'ouverture (jamais remis à zéro).
//!
//! Une image de la file aller porte le bus du module (stéréo), puis pour chaque voie de clip
//! son son stéréo et le numéro de la chaîne de plugins qui doit le traiter (bits d'un `u32`,
//! 0 = aucune). La file retour est en stéréo.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const MAGIC: u64 = 0x5354_4152_5653_5433; // « STARVST3 »
const HEADER_BYTES: usize = 1024;
/// Canaux de chaque file (stéréo entrelacé).
pub const CHANNELS: usize = 2;

#[repr(C)]
struct Header {
    magic: u64,
    capacity: u64,
    in_w: AtomicU64,
    _p0: [u64; 7],
    in_r: AtomicU64,
    _p1: [u64; 7],
    out_w: AtomicU64,
    _p2: [u64; 7],
    out_r: AtomicU64,
    _p3: [u64; 7],
    /// Battement de l'hôte : incrémenté à chaque tour de sa boucle audio.
    host_beat: AtomicU64,
    /// Slots contournés (bit i = slot i), lu par l'hôte à chaque bloc.
    bypass: AtomicU32,
    /// 1 quand l'hôte traite le son.
    ready: AtomicU32,
    /// Latence totale des plugins de la chaîne, en images (information).
    latency: AtomicU32,
    /// Fréquence d'échantillonnage demandée par l'appli.
    sample_rate: AtomicU32,
    /// Taille de bloc maximale que l'hôte doit annoncer aux plugins.
    max_block: AtomicU32,
    /// Voies de clips dans chaque image de la file aller.
    lanes: u32,
    /// Temps passé à traiter le son (ns) et images traitées, depuis l'ouverture : charge de l'hôte.
    busy_ns: AtomicU64,
    done_frames: AtomicU64,
    /// Pic de charge d'un passage, en millièmes du temps réel (remis à zéro à la lecture).
    peak_load: AtomicU32,
}

/// Valeurs par image de la file aller pour `lanes` voies de clips.
pub fn input_stride(lanes: usize) -> usize {
    CHANNELS + lanes * (CHANNELS + 1)
}

const _: () = assert!(std::mem::size_of::<Header>() <= HEADER_BYTES);

/// Une mémoire partagée ouverte (par l'appli ou par l'hôte).
pub struct Shm {
    _map: memmap2::MmapMut,
    _file: File,
    base: *mut u8,
    capacity: usize,
    stride: usize,
    path: PathBuf,
    owner: bool,
}

// Les compteurs sont atomiques et chaque file n'a qu'un écrivain et un lecteur.
unsafe impl Send for Shm {}
unsafe impl Sync for Shm {}

/// Dossier des fichiers de mémoire partagée : en mémoire vive sous Linux.
fn shm_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        let p = Path::new("/dev/shm");
        if p.is_dir() {
            return p.to_path_buf();
        }
    }
    std::env::temp_dir()
}

fn open_options(create: bool) -> OpenOptions {
    let mut o = OpenOptions::new();
    o.read(true).write(true);
    if create {
        o.create_new(true);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Fichier temporaire : Windows le garde en cache sans l'écrire sur le disque.
        o.attributes(windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_TEMPORARY);
    }
    o
}

/// Retire les fichiers laissés par des applis qui ont planté (une fois par lancement).
fn clean_stale(dir: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix("star-vst3-") else {
                continue;
            };
            let Some(pid) = rest.split('-').next().and_then(|p| p.parse::<u32>().ok()) else {
                continue;
            };
            if pid == std::process::id() {
                continue;
            }
            #[cfg(unix)]
            let alive = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
            // Windows refuse d'effacer un fichier encore ouvert : on peut toujours essayer.
            #[cfg(not(unix))]
            let alive = false;
            if !alive {
                let _ = std::fs::remove_file(e.path());
            }
        }
    });
}

impl Shm {
    /// Crée une mémoire partagée neuve (côté appli). `capacity` : images par file.
    /// `lanes` : voies de clips (voir l'en-tête du module).
    pub fn create(
        tag: &str,
        capacity: usize,
        lanes: usize,
        sample_rate: u32,
        max_block: u32,
    ) -> io::Result<Self> {
        let capacity = capacity.next_power_of_two();
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        clean_stale(&shm_dir());
        let path = shm_dir().join(format!("star-vst3-{}-{tag}-{n}.shm", std::process::id()));
        let file = open_options(true).open(&path)?;
        let stride = input_stride(lanes);
        let bytes = HEADER_BYTES + capacity * (stride + CHANNELS) * 4;
        file.set_len(bytes as u64)?;
        let mut map = unsafe { memmap2::MmapMut::map_mut(&file)? };
        let base = map.as_mut_ptr();
        let shm = Self {
            _map: map,
            _file: file,
            base,
            capacity,
            stride,
            path,
            owner: true,
        };
        unsafe {
            let h = base as *mut Header;
            std::ptr::addr_of_mut!((*h).capacity).write(capacity as u64);
            std::ptr::addr_of_mut!((*h).lanes).write(lanes as u32);
            std::ptr::addr_of_mut!((*h).magic).write(MAGIC);
        }
        shm.header()
            .sample_rate
            .store(sample_rate, Ordering::Relaxed);
        shm.header().max_block.store(max_block, Ordering::Release);
        Ok(shm)
    }

    /// Ouvre la mémoire partagée créée par l'appli (côté hôte).
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = open_options(false).open(path)?;
        let mut map = unsafe { memmap2::MmapMut::map_mut(&file)? };
        if map.len() < HEADER_BYTES {
            return Err(io::Error::other("mémoire partagée trop petite"));
        }
        let base = map.as_mut_ptr();
        let (magic, capacity, lanes) = unsafe {
            let h = base as *const Header;
            (
                std::ptr::addr_of!((*h).magic).read(),
                std::ptr::addr_of!((*h).capacity).read() as usize,
                std::ptr::addr_of!((*h).lanes).read() as usize,
            )
        };
        let stride = input_stride(lanes.min(64));
        if magic != MAGIC
            || !capacity.is_power_of_two()
            || map.len() < HEADER_BYTES + capacity * (stride + CHANNELS) * 4
        {
            return Err(io::Error::other("mémoire partagée invalide"));
        }
        Ok(Self {
            _map: map,
            _file: file,
            base,
            capacity,
            stride,
            path: path.to_path_buf(),
            owner: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn header(&self) -> &Header {
        unsafe { &*(self.base as *const Header) }
    }

    fn ring(&self, output: bool) -> *mut f32 {
        let off = HEADER_BYTES
            + if output {
                self.capacity * self.stride * 4
            } else {
                0
            };
        unsafe { self.base.add(off) as *mut f32 }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Valeurs par image de la file aller.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Voies de clips de la file aller.
    pub fn lanes(&self) -> usize {
        (self.stride - CHANNELS) / (CHANNELS + 1)
    }

    pub fn sample_rate(&self) -> u32 {
        self.header().sample_rate.load(Ordering::Acquire)
    }

    pub fn max_block(&self) -> u32 {
        self.header().max_block.load(Ordering::Acquire)
    }

    pub fn set_bypass(&self, mask: u32) {
        self.header().bypass.store(mask, Ordering::Relaxed);
    }

    pub fn bypass(&self) -> u32 {
        self.header().bypass.load(Ordering::Relaxed)
    }

    pub fn set_ready(&self, ready: bool) {
        self.header().ready.store(ready as u32, Ordering::Release);
    }

    pub fn is_ready(&self) -> bool {
        self.header().ready.load(Ordering::Acquire) == 1
    }

    pub fn beat(&self) {
        self.header().host_beat.fetch_add(1, Ordering::Relaxed);
    }

    pub fn host_beat(&self) -> u64 {
        self.header().host_beat.load(Ordering::Relaxed)
    }

    pub fn set_latency(&self, frames: u32) {
        self.header().latency.store(frames, Ordering::Relaxed);
    }

    pub fn latency(&self) -> u32 {
        self.header().latency.load(Ordering::Relaxed)
    }

    /// Côté hôte : `frames` images traitées en `ns` nanosecondes.
    pub fn add_work(&self, ns: u64, frames: usize) {
        let h = self.header();
        h.busy_ns.fetch_add(ns, Ordering::Relaxed);
        h.done_frames.fetch_add(frames as u64, Ordering::Relaxed);
    }

    /// Côté hôte : charge mesurée sur une courte fenêtre (1 = tout le temps réel), pour le pic.
    pub fn note_load(&self, load: f32) {
        self.header()
            .peak_load
            .fetch_max((load * 1000.0).clamp(0.0, 1e6) as u32, Ordering::Relaxed);
    }

    /// (temps de traitement en ns, images traitées) depuis l'ouverture.
    pub fn work(&self) -> (u64, u64) {
        let h = self.header();
        (
            h.busy_ns.load(Ordering::Relaxed),
            h.done_frames.load(Ordering::Relaxed),
        )
    }

    /// Pic de charge depuis le dernier appel (1 = tout le temps réel).
    pub fn take_peak_load(&self) -> f32 {
        self.header().peak_load.swap(0, Ordering::Relaxed) as f32 / 1000.0
    }

    // --- Côté appli ---

    /// Ajoute `src` (images de `stride()` valeurs) à la file aller. Tout ou rien.
    pub fn push_input(&self, src: &[f32]) -> bool {
        let h = self.header();
        let frames = src.len() / self.stride;
        let w = h.in_w.load(Ordering::Relaxed);
        let r = h.in_r.load(Ordering::Acquire);
        if (w - r) as usize + frames > self.capacity {
            return false;
        }
        unsafe { copy_in(self.ring(false), self.capacity, self.stride, w, src) };
        h.in_w.store(w + frames as u64, Ordering::Release);
        true
    }

    /// Images traitées prêtes dans la file retour.
    pub fn output_available(&self) -> usize {
        let h = self.header();
        (h.out_w.load(Ordering::Acquire) - h.out_r.load(Ordering::Relaxed)) as usize
    }

    /// Images envoyées à l'hôte et pas encore revenues.
    pub fn in_flight(&self) -> usize {
        let h = self.header();
        (h.in_w.load(Ordering::Relaxed) - h.out_r.load(Ordering::Relaxed)) as usize
    }

    /// Retire `dst.len() / 2` images de la file retour, si elles y sont toutes.
    pub fn pop_output(&self, dst: &mut [f32]) -> bool {
        let h = self.header();
        let frames = dst.len() / CHANNELS;
        let r = h.out_r.load(Ordering::Relaxed);
        let w = h.out_w.load(Ordering::Acquire);
        if ((w - r) as usize) < frames {
            return false;
        }
        unsafe { copy_out(self.ring(true), self.capacity, CHANNELS, r, dst) };
        h.out_r.store(r + frames as u64, Ordering::Release);
        true
    }

    /// Jette des images de la file retour (rattrapage après un retard de l'hôte).
    pub fn skip_output(&self, frames: usize) {
        let h = self.header();
        let r = h.out_r.load(Ordering::Relaxed);
        let w = h.out_w.load(Ordering::Acquire);
        let n = frames.min((w - r) as usize);
        h.out_r.store(r + n as u64, Ordering::Release);
    }

    // --- Côté hôte ---

    /// Images en attente dans la file aller.
    pub fn input_available(&self) -> usize {
        let h = self.header();
        (h.in_w.load(Ordering::Acquire) - h.in_r.load(Ordering::Relaxed)) as usize
    }

    /// Lit `dst.len() / stride()` images de la file aller (l'appelant a vérifié qu'elles y sont).
    pub fn read_input(&self, dst: &mut [f32]) {
        let h = self.header();
        let frames = dst.len() / self.stride;
        let r = h.in_r.load(Ordering::Relaxed);
        unsafe { copy_out(self.ring(false), self.capacity, self.stride, r, dst) };
        h.in_r.store(r + frames as u64, Ordering::Release);
    }

    /// Place libre dans la file retour.
    pub fn output_space(&self) -> usize {
        let h = self.header();
        self.capacity - (h.out_w.load(Ordering::Relaxed) - h.out_r.load(Ordering::Acquire)) as usize
    }

    /// Écrit `src` dans la file retour (l'appelant a vérifié la place).
    pub fn write_output(&self, src: &[f32]) {
        let h = self.header();
        let frames = src.len() / CHANNELS;
        let w = h.out_w.load(Ordering::Relaxed);
        unsafe { copy_in(self.ring(true), self.capacity, CHANNELS, w, src) };
        h.out_w.store(w + frames as u64, Ordering::Release);
    }
}

impl Drop for Shm {
    fn drop(&mut self) {
        if self.owner {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

unsafe fn copy_in(ring: *mut f32, capacity: usize, stride: usize, pos: u64, src: &[f32]) {
    let start = (pos as usize & (capacity - 1)) * stride;
    let total = capacity * stride;
    let first = src.len().min(total - start);
    std::ptr::copy_nonoverlapping(src.as_ptr(), ring.add(start), first);
    std::ptr::copy_nonoverlapping(src.as_ptr().add(first), ring, src.len() - first);
}

unsafe fn copy_out(ring: *const f32, capacity: usize, stride: usize, pos: u64, dst: &mut [f32]) {
    let start = (pos as usize & (capacity - 1)) * stride;
    let total = capacity * stride;
    let first = dst.len().min(total - start);
    std::ptr::copy_nonoverlapping(ring.add(start), dst.as_mut_ptr(), first);
    std::ptr::copy_nonoverlapping(ring, dst.as_mut_ptr().add(first), dst.len() - first);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_avec_bouclage() {
        let a = Shm::create("test", 8, 0, 48000, 64).unwrap();
        let b = Shm::open(a.path()).unwrap();
        assert_eq!(b.sample_rate(), 48000);
        for round in 0..10u32 {
            let src: Vec<f32> = (0..10).map(|i| (round * 10 + i) as f32).collect();
            assert!(a.push_input(&src));
            assert_eq!(b.input_available(), 5);
            let mut mid = vec![0.0; 10];
            b.read_input(&mut mid);
            assert_eq!(mid, src);
            b.write_output(&mid);
            let mut back = vec![0.0; 10];
            assert!(a.pop_output(&mut back));
            assert_eq!(back, src);
        }
        assert!(!a.push_input(&[0.0; 18]), "plus que la capacité");
        let path = a.path().to_path_buf();
        drop(b);
        drop(a);
        assert!(!path.exists());
    }

    #[test]
    fn voies_de_clips() {
        let a = Shm::create("test-voies", 8, 2, 48000, 64).unwrap();
        let b = Shm::open(a.path()).unwrap();
        assert_eq!((b.lanes(), b.stride()), (2, 8));
        let src: Vec<f32> = (0..24).map(|i| i as f32).collect();
        assert!(a.push_input(&src));
        assert_eq!(b.input_available(), 3);
        let mut mid = vec![0.0; 24];
        b.read_input(&mut mid);
        assert_eq!(mid, src);
        b.write_output(&mid[..6]);
        let mut back = vec![0.0; 6];
        assert!(a.pop_output(&mut back));
        assert_eq!(back, src[..6]);
    }
}
