//! Recherche des plugins VST3 installés. Chaque fichier est ouvert dans un processus à part
//! (`exe --vst3-scan <fichier>`) : un plugin qui plante ou se bloque est juste écarté.
//! Le résultat est gardé en cache (chemin, taille, date) pour que les scans suivants soient
//! immédiats.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::protocol::PluginInfo;

/// Temps laissé à un plugin pour se décrire.
const SCAN_TIMEOUT: Duration = Duration::from_secs(20);

/// Dossiers VST3 standard du système.
pub fn default_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(windows)]
    {
        if let Some(p) = std::env::var_os("CommonProgramFiles") {
            v.push(PathBuf::from(p).join("VST3"));
        }
        if let Some(p) = std::env::var_os("LOCALAPPDATA") {
            v.push(
                PathBuf::from(p)
                    .join("Programs")
                    .join("Common")
                    .join("VST3"),
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(h) = std::env::var_os("HOME") {
            v.push(PathBuf::from(h).join("Library/Audio/Plug-Ins/VST3"));
        }
        v.push(PathBuf::from("/Library/Audio/Plug-Ins/VST3"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(h) = std::env::var_os("HOME") {
            v.push(PathBuf::from(h).join(".vst3"));
        }
        v.push(PathBuf::from("/usr/lib/vst3"));
        v.push(PathBuf::from("/usr/local/lib/vst3"));
    }
    v
}

/// Les fichiers `.vst3` sous ces dossiers (sans entrer dans les paquets `.vst3`).
pub fn find_bundles(dirs: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            let is_vst3 = p
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("vst3"));
            if is_vst3 {
                out.push(p);
            } else if depth < 4 && p.is_dir() {
                walk(&p, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        walk(d, 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Processus de scan : décrit les effets d'un fichier sur la sortie standard (JSON).
pub fn child_main(args: &[String]) -> i32 {
    let Some(path) = args.first() else { return 2 };
    match crate::module::Module::load(Path::new(path)) {
        Ok(m) => {
            let list = m.effects();
            println!(
                "{}",
                serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
            );
            // Pas de déchargement : certains plugins plantent à la sortie, le résultat est déjà écrit.
            std::mem::forget(m);
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CacheEntry {
    size: u64,
    modified: u64,
    plugins: Vec<PluginInfo>,
    error: Option<String>,
}

/// Résultat d'un scan.
#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub plugins: Vec<PluginInfo>,
    /// Fichiers écartés, avec la raison.
    pub failed: Vec<(PathBuf, String)>,
}

/// Empreinte d'un fichier ou d'un paquet `.vst3` (taille et date de sa bibliothèque).
fn fingerprint(p: &Path) -> (u64, u64) {
    let meta = |q: &Path| {
        std::fs::metadata(q).ok().map(|m| {
            (
                m.len(),
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
            )
        })
    };
    if p.is_file() {
        return meta(p).unwrap_or_default();
    }
    // Paquet : date la plus récente parmi ses fichiers (deux niveaux sous Contents).
    let mut best = (0, 0);
    if let Ok(rd) = std::fs::read_dir(p.join("Contents")) {
        for e in rd.flatten() {
            if let Ok(rd2) = std::fs::read_dir(e.path()) {
                for f in rd2.flatten() {
                    if let Some((s, m)) = meta(&f.path()) {
                        best = (best.0 + s, best.1.max(m));
                    }
                }
            }
        }
    }
    best
}

/// Scanne les dossiers standard. `exe` : l'exécutable à lancer en scanner (l'appli elle-même).
/// `progress(fait, total)` est appelé après chaque fichier.
pub fn scan(
    exe: &Path,
    cache_file: Option<&Path>,
    extra_dirs: &[PathBuf],
    mut progress: impl FnMut(usize, usize),
) -> ScanResult {
    let mut dirs = default_dirs();
    dirs.extend(extra_dirs.iter().cloned());
    let bundles = find_bundles(&dirs);
    let mut cache: HashMap<String, CacheEntry> = cache_file
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let total = bundles.len();
    // Empreintes et cache d'abord ; les fichiers nouveaux ou changés sont ouverts en parallèle.
    let mut entries: Vec<Option<CacheEntry>> = Vec::with_capacity(total);
    let mut todo = Vec::new();
    for (i, b) in bundles.iter().enumerate() {
        let (size, modified) = fingerprint(b);
        match cache.remove(&*b.to_string_lossy()) {
            Some(e) if e.size == size && e.modified == modified => entries.push(Some(e)),
            _ => {
                entries.push(None);
                todo.push((i, size, modified));
            }
        }
    }
    let mut done = total - todo.len();
    progress(done, total);
    if !todo.is_empty() {
        let workers = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(2, 6)
            .min(todo.len());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|sc| {
            for _ in 0..workers {
                let (tx, next, todo, bundles) = (tx.clone(), &next, &todo, &bundles);
                sc.spawn(move || loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(i, size, modified)) = todo.get(k) else {
                        break;
                    };
                    let (plugins, error) = match scan_one(exe, &bundles[i]) {
                        Ok(p) => (p, None),
                        Err(e) => (Vec::new(), Some(e)),
                    };
                    if tx
                        .send((
                            i,
                            CacheEntry {
                                size,
                                modified,
                                plugins,
                                error,
                            },
                        ))
                        .is_err()
                    {
                        break;
                    }
                });
            }
            drop(tx);
            for (i, e) in rx {
                entries[i] = Some(e);
                done += 1;
                progress(done, total);
            }
        });
    }
    let mut result = ScanResult::default();
    let mut fresh = HashMap::new();
    for (b, entry) in bundles.iter().zip(entries) {
        let Some(entry) = entry else { continue };
        result.plugins.extend(entry.plugins.iter().cloned());
        if let Some(e) = &entry.error {
            result.failed.push((b.clone(), e.clone()));
        }
        fresh.insert(b.to_string_lossy().into_owned(), entry);
    }
    if let Some(f) = cache_file {
        if let Ok(json) = serde_json::to_vec_pretty(&fresh) {
            let _ = std::fs::write(f, json);
        }
    }
    result.plugins.sort_by(|a, b| {
        a.vendor
            .to_lowercase()
            .cmp(&b.vendor.to_lowercase())
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    result
}

/// Décrit un fichier dans un processus à part.
pub fn scan_one(exe: &Path, bundle: &Path) -> Result<Vec<PluginInfo>, String> {
    let mut cmd = Command::new(exe);
    cmd.arg(crate::SCAN_ARG)
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // pas de console
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("sortie du scanner")?;
    let mut stderr = child.stderr.take().ok_or("sortie du scanner")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() > SCAN_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let out = reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    // Le résultat compte même si le plugin a planté en se fermant.
    if let Some(line) = out.lines().find(|l| l.starts_with('[')) {
        if let Ok(list) = serde_json::from_str::<Vec<PluginInfo>>(line) {
            return Ok(list);
        }
    }
    match status {
        None => Err("le plugin ne répond pas".into()),
        Some(_) if !err.trim().is_empty() => {
            Err(err.trim().lines().last().unwrap_or_default().to_string())
        }
        Some(s) => Err(format!("le plugin s'est arrêté ({s})")),
    }
}
