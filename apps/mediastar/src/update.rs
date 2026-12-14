//! Mise à jour de MediaStar depuis les releases GitHub (dépôt public `acetayls/MediaStar`).
//! MediaStar embarque JingleStar, CueStar et OldStar : une seule mise à jour pour tout.
//!
//! - Vérification au lancement de l'accueil, en tâche de fond, silencieuse hors ligne, au plus
//!   toutes les 12 h tant qu'il n'y a rien de nouveau ; désactivable, et à la demande.
//! - Seuls les tags `mediastar-vX.Y.Z` comptent (le dépôt a aussi `cuestar-v…`, `jinglestar-v…`),
//!   ni brouillons ni préversions.
//! - Rien n'est téléchargé sans un clic : les notes de la release sont montrées avant.
//! - Le fichier de la plateforme est téléchargé dans le dossier temporaire, sa taille et son
//!   SHA-256 (publiés par GitHub, obligatoires) vérifiés, puis on confirme avant de quitter et
//!   d'installer. L'empreinte est revérifiée juste avant de lancer le fichier, qui reste ouvert
//!   sans partage en écriture jusqu'à la fin de MediaStar. HTTPS seulement, redirections comprises.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::RichText;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use star_core::i18n::tr;
use star_ui::theme;

const RELEASES_URL: &str = "https://api.github.com/repos/acetayls/MediaStar/releases?per_page=30";
const TAG_PREFIX: &str = "mediastar-v";

/// Version `X.Y.Z`, comparée nombre par nombre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// `0.0.4` ; refuse les suffixes (`0.0.4-beta`) : les préversions sont ignorées.
    pub fn parse(s: &str) -> Option<Self> {
        let num = |p: Option<&str>| {
            p.filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))?
                .parse()
                .ok()
        };
        let mut it = s.split('.');
        let v = Version(num(it.next())?, num(it.next())?, num(it.next())?);
        it.next().is_none().then_some(v)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Version de cet exécutable.
pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("version de Cargo.toml au format X.Y.Z")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Empreinte publiée par GitHub (`sha256:…` dans l'API), 64 chiffres hexadécimaux en minuscules.
    /// Sans elle, le fichier n'est pas proposé à l'installation.
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    /// Notes de la release (Markdown).
    pub notes: String,
    /// Page de la release sur GitHub.
    pub page: String,
    /// Fichier de cette plateforme, s'il est publié.
    pub asset: Option<Asset>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    /// « uploaded » une fois le fichier complet sur GitHub (« new » pendant l'envoi).
    #[serde(default)]
    state: Option<String>,
}

/// Fin du nom du fichier à installer sur cette plateforme (`MediaStar-<version><fin>`), comme le
/// produit `build-mediastar.yml`. Windows : l'installeur, pas le zip portable.
pub fn asset_suffix() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("-windows-x64-setup.exe")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("-macos-apple-silicon.dmg")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("-macos-intel.dmg")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("-linux-x86_64.AppImage")
    } else {
        None
    }
}

/// La release de MediaStar la plus récente, si elle est plus récente que `current`, dans la
/// réponse JSON de l'API GitHub. `suffix` : voir [`asset_suffix`].
pub fn newest(
    json: &str,
    current: Version,
    suffix: Option<&str>,
) -> Result<Option<Release>, String> {
    let list: Vec<GhRelease> =
        serde_json::from_str(json).map_err(|e| format!("réponse de GitHub illisible : {e}"))?;
    let best = list
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((Version::parse(r.tag_name.strip_prefix(TAG_PREFIX)?)?, r)))
        .max_by_key(|(v, _)| *v);
    let Some((version, r)) = best.filter(|(v, _)| *v > current) else {
        return Ok(None);
    };
    let want = suffix.map(|s| format!("MediaStar-{version}{s}"));
    let asset = r
        .assets
        .into_iter()
        .find(|a| {
            Some(&a.name) == want.as_ref() && a.state.as_deref().is_none_or(|s| s == "uploaded")
        })
        .map(|a| Asset {
            sha256: a
                .digest
                .and_then(|d| d.strip_prefix("sha256:").map(str::to_ascii_lowercase))
                .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())),
            name: a.name,
            url: a.browser_download_url,
            size: a.size,
        });
    Ok(Some(Release {
        version,
        notes: r.body.unwrap_or_default(),
        page: r.html_url,
        asset,
    }))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(&format!("MediaStar/{}", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .build()
}

/// Interroge GitHub : la release plus récente que cette version, s'il y en a une.
pub fn check() -> Result<Option<Release>, String> {
    let body = agent()
        .get(RELEASES_URL)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    newest(&body, current(), asset_suffix())
}

/// Téléchargement en cours, suivi par l'interface.
pub struct Download {
    pub total: u64,
    pub done: AtomicU64,
    pub cancel: AtomicBool,
    /// Fichier vérifié, ou l'erreur ; `None` tant que ce n'est pas fini.
    pub result: Mutex<Option<Result<PathBuf, String>>>,
}

/// Lance le téléchargement de `asset` en tâche de fond.
pub fn start_download(asset: Asset, ctx: egui::Context) -> Arc<Download> {
    let dl = Arc::new(Download {
        total: asset.size,
        done: AtomicU64::new(0),
        cancel: AtomicBool::new(false),
        result: Mutex::new(None),
    });
    let job = dl.clone();
    std::thread::spawn(move || {
        let r = download(&asset, &job, &ctx);
        *job.result.lock().unwrap() = Some(r);
        ctx.request_repaint();
    });
    dl
}

/// SHA-256 d'un fichier, en hexadécimal minuscule.
fn sha256_of(mut r: impl Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match r.read(&mut buf)? {
            0 => break,
            n => hasher.update(&buf[..n]),
        }
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn download(asset: &Asset, dl: &Download, ctx: &egui::Context) -> Result<PathBuf, String> {
    let Some(want) = &asset.sha256 else {
        return Err(tr(
            "pas d'empreinte SHA-256 publiée pour ce fichier",
            "no SHA-256 published for this file",
        )
        .into());
    };
    if !asset.url.starts_with("https://github.com/") {
        return Err(format!(
            "{} : {}",
            tr(
                "adresse de téléchargement inattendue",
                "unexpected download address"
            ),
            asset.url
        ));
    }
    let dir = std::env::temp_dir().join("MediaStar-mise-a-jour");
    // Fichiers d'une mise à jour précédente (installée ou abandonnée) : retirés.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(&asset.name);
    let part = dir.join(format!("{}.part", asset.name));
    let fail = |msg: String| {
        let _ = std::fs::remove_file(&part);
        Err(msg)
    };
    let mut reader = agent()
        .get(&asset.url)
        .call()
        .map_err(|e| e.to_string())?
        .into_reader();
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        if dl.cancel.load(Ordering::Relaxed) {
            drop(file);
            return fail(star_core::i18n::tr("Téléchargement annulé", "Download cancelled").into());
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(file);
                return fail(e.to_string());
            }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            drop(file);
            return fail(e.to_string());
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        dl.done.store(done, Ordering::Relaxed);
        if done > asset.size {
            drop(file);
            return fail(
                star_core::i18n::tr("fichier plus gros qu'annoncé", "file larger than announced")
                    .into(),
            );
        }
        ctx.request_repaint();
    }
    if let Err(e) = file.sync_all() {
        drop(file);
        return fail(e.to_string());
    }
    drop(file);
    if done != asset.size {
        return fail(format!(
            "{} ({done} / {})",
            star_core::i18n::tr("fichier incomplet", "incomplete file"),
            asset.size
        ));
    }
    if &hex(&hasher.finalize()) != want {
        return fail(
            tr(
                "empreinte SHA-256 différente de celle publiée",
                "SHA-256 differs from the published one",
            )
            .into(),
        );
    }
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(path)
}

/// Vrai si cette copie de MediaStar peut être remplacée par le fichier téléchargé : installée par
/// l'installeur sous Windows (désinstalleur Inno Setup à côté de l'exe), lancée depuis son
/// AppImage sous Linux, toujours sous macOS (le .dmg s'ouvre). Sinon (zip portable, build de
/// développement), on propose la page de la release.
pub fn can_install() -> bool {
    if cfg!(windows) {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("unins000.exe").is_file()))
            .unwrap_or(false)
    } else if cfg!(target_os = "macos") {
        true
    } else {
        std::env::var_os("APPIMAGE").is_some()
    }
}

/// Fichier téléchargé gardé ouvert sans partage en écriture : personne ne peut le remplacer
/// entre sa dernière vérification et son lancement. Fermé quand MediaStar quitte.
static LOCKED: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// Rouvre le fichier téléchargé en interdisant toute écriture, et revérifie son empreinte.
fn lock_and_verify(path: &Path, sha256: &str) -> Result<(), String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1); // FILE_SHARE_READ : lecture (et lancement) seulement
    }
    let file = opts.open(path).map_err(|e| e.to_string())?;
    if sha256_of(&file).map_err(|e| e.to_string())? != sha256 {
        return Err(tr(
            "le fichier téléchargé a changé depuis sa vérification",
            "the downloaded file changed since it was verified",
        )
        .into());
    }
    *LOCKED.lock().unwrap() = Some(file);
    Ok(())
}

/// Lance l'installation du fichier téléchargé, après avoir revérifié son empreinte ; MediaStar
/// doit ensuite quitter.
/// Windows : l'installeur (il demande les droits d'administrateur et ferme les modules ouverts) ;
/// macOS : ouvre le .dmg ; Linux : remplace l'AppImage en place (les raccourcis lancent la
/// nouvelle) et la lance.
pub fn install(path: &Path, sha256: &str) -> Result<(), String> {
    lock_and_verify(path, sha256)?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        // ShellExecute : l'invite d'élévation de l'installeur s'affiche (un lancement direct
        // échouerait, l'installeur demande les droits d'administrateur). Pas de cmd : aucun
        // caractère du chemin n'est interprété.
        let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, file) = (wide("open".as_ref()), wide(path.as_os_str()));
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // Valeur > 32 : lancé ; sinon code d'erreur (5 : élévation refusée).
        if r as usize > 32 {
            Ok(())
        } else {
            Err(format!(
                "{} ({})",
                tr(
                    "lancement de l'installeur refusé",
                    "installer launch refused"
                ),
                r as usize
            ))
        }
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Copie à côté puis renommage par-dessus l'ancienne : l'AppImage en cours garde son
        // fichier ouvert, et le chemin ne mène jamais à un fichier à moitié copié.
        let old = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .ok_or("AppImage introuvable")?;
        let tmp = star_core::document::with_suffix(&old, ".new");
        std::fs::copy(path, &tmp).map_err(|e| e.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &old).map_err(|e| e.to_string())?;
        std::process::Command::new(&old)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

// ------------------------------------------------------------------- interface

type CheckResult = Arc<Mutex<Option<Result<Option<Release>, String>>>>;

enum State {
    Idle,
    /// `silent` : vérification du lancement, dont l'échec (hors ligne) n'est pas signalé.
    Checking {
        result: CheckResult,
        silent: bool,
    },
    UpToDate,
    Failed(String),
    /// `error` : échec du dernier téléchargement.
    Available {
        release: Release,
        error: Option<String>,
    },
    Downloading {
        release: Release,
        dl: Arc<Download>,
    },
    Ready {
        release: Release,
        path: PathBuf,
        sha256: String,
    },
}

/// Ce que l'accueil doit faire après un passage dans [`Updater`].
#[derive(Default)]
pub struct Outcome {
    /// Une vérification n'a rien trouvé de nouveau : retenir sa date.
    pub up_to_date: bool,
    /// Case « Vérifier au lancement » changée : enregistrer les réglages.
    pub settings_changed: bool,
    /// L'installation est lancée : quitter MediaStar.
    pub quit: bool,
}

/// Vérification, notes de version, téléchargement et installation, avec la fenêtre « Mise à jour ».
pub struct Updater {
    state: State,
    pub open: bool,
}

impl Updater {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            open: false,
        }
    }

    /// Lance une vérification en tâche de fond.
    pub fn check(&mut self, ctx: &egui::Context, silent: bool) {
        let result: CheckResult = Arc::new(Mutex::new(None));
        let slot = result.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            *slot.lock().unwrap() = Some(check());
            ctx.request_repaint();
        });
        self.state = State::Checking { result, silent };
    }

    /// Version proposée, pour la pastille de la barre du haut.
    pub fn available(&self) -> Option<Version> {
        match &self.state {
            State::Available { release, .. }
            | State::Downloading { release, .. }
            | State::Ready { release, .. } => Some(release.version),
            _ => None,
        }
    }

    /// Relève la vérification et le téléchargement en cours, puis affiche la fenêtre si elle est
    /// ouverte. `auto` : réglage « Vérifier au lancement » ; `modules_open` : des modules tournent
    /// encore.
    pub fn ui(&mut self, ctx: &egui::Context, auto: &mut bool, modules_open: bool) -> Outcome {
        let mut out = Outcome::default();
        self.poll(&mut out);
        if !self.open {
            return out;
        }
        let mut open = true;
        egui::Window::new(tr("Mise à jour de MediaStar", "MediaStar update"))
            .id(egui::Id::unique("mise-a-jour"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} : {}",
                    tr("Version installée", "Installed version"),
                    current()
                ));
                if ui
                    .checkbox(
                        auto,
                        tr(
                            "Vérifier au lancement (au plus toutes les 12 h)",
                            "Check at startup (at most every 12 h)",
                        ),
                    )
                    .changed()
                {
                    out.settings_changed = true;
                }
                ui.separator();
                self.body(ui, modules_open, &mut out);
            });
        if !open {
            self.open = false;
        }
        out
    }

    fn poll(&mut self, out: &mut Outcome) {
        let next = match &self.state {
            State::Checking { result, silent } => match result.lock().unwrap().take() {
                None => None,
                Some(Ok(Some(release))) => Some(State::Available {
                    release,
                    error: None,
                }),
                Some(Ok(None)) => {
                    out.up_to_date = true;
                    Some(State::UpToDate)
                }
                Some(Err(_)) if *silent => Some(State::Idle),
                Some(Err(e)) => Some(State::Failed(e)),
            },
            State::Downloading { release, dl } => match dl.result.lock().unwrap().take() {
                None => None,
                Some(Ok(path)) => Some(State::Ready {
                    sha256: release
                        .asset
                        .as_ref()
                        .and_then(|a| a.sha256.clone())
                        .unwrap_or_default(),
                    release: release.clone(),
                    path,
                }),
                Some(Err(e)) => Some(State::Available {
                    release: release.clone(),
                    error: Some(e),
                }),
            },
            _ => None,
        };
        if let Some(s) = next {
            self.state = s;
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, modules_open: bool, out: &mut Outcome) {
        let ctx = ui.ctx().clone();
        let mut check_now = false;
        let mut next = None;
        match &self.state {
            State::Idle | State::UpToDate | State::Failed(_) => {
                match &self.state {
                    State::UpToDate => {
                        ui.label(tr("MediaStar est à jour.", "MediaStar is up to date."));
                    }
                    State::Failed(e) => {
                        ui.colored_label(
                            theme::STOP,
                            format!("{} : {e}", tr("Vérification impossible", "Could not check")),
                        );
                    }
                    _ => {}
                }
                check_now = ui.button(tr("Vérifier maintenant", "Check now")).clicked();
            }
            State::Checking { .. } => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr(
                        "Recherche d'une nouvelle version…",
                        "Looking for a new version…",
                    ));
                });
            }
            State::Available { release, error } => {
                ui.heading(format!(
                    "{} {}",
                    tr("Version disponible :", "Version available:"),
                    release.version
                ));
                notes(ui, release);
                if let Some(e) = error {
                    ui.colored_label(theme::STOP, e);
                }
                match &release.asset {
                    Some(asset) if can_install() && asset.sha256.is_some() => {
                        let label = format!(
                            "{} ({:.0} {})",
                            tr("Télécharger", "Download"),
                            asset.size as f64 / 1e6,
                            tr("Mo", "MB")
                        );
                        if ui.button(label).clicked() {
                            next = Some(State::Downloading {
                                release: release.clone(),
                                dl: start_download(asset.clone(), ctx.clone()),
                            });
                        }
                    }
                    _ => {
                        ui.label(RichText::new(tr(
                            "Cette copie ne peut pas se mettre à jour seule (version portable, de développement, plateforme sans paquet, ou fichier publié sans empreinte) : téléchargez la nouvelle version sur sa page.",
                            "This copy cannot update itself (portable or development build, no package for this platform, or file published without a checksum): download the new version from its page.",
                        )).color(theme::TEXT_DIM));
                        ui.hyperlink_to(
                            tr("Ouvrir la page de téléchargement", "Open the download page"),
                            &release.page,
                        );
                    }
                }
            }
            State::Downloading { release, dl } => {
                ui.heading(format!(
                    "{} {}",
                    tr("Téléchargement de la version", "Downloading version"),
                    release.version
                ));
                let done = dl.done.load(Ordering::Relaxed);
                let frac = if dl.total > 0 {
                    done as f32 / dl.total as f32
                } else {
                    0.0
                };
                ui.add(egui::ProgressBar::new(frac).text(format!(
                    "{:.1} / {:.1} {}",
                    done as f64 / 1e6,
                    dl.total as f64 / 1e6,
                    tr("Mo", "MB")
                )));
                if ui.button(tr("Annuler", "Cancel")).clicked() {
                    dl.cancel.store(true, Ordering::Relaxed);
                }
            }
            State::Ready {
                release,
                path,
                sha256,
            } => {
                ui.heading(format!(
                    "{} {} {}",
                    tr("Version", "Version"),
                    release.version,
                    tr("prête à installer", "ready to install")
                ));
                ui.label(tr(
                    "Téléchargement terminé, taille et empreinte vérifiées.",
                    "Download complete, size and checksum verified.",
                ));
                if modules_open {
                    ui.colored_label(
                        theme::ACCENT,
                        tr(
                            "Des modules sont encore ouverts : l'installation les fermera. Ne pas installer pendant un spectacle.",
                            "Modules are still open: installing will close them. Do not install during a show.",
                        ),
                    );
                }
                let label = if cfg!(target_os = "macos") {
                    tr(
                        "Quitter MediaStar et ouvrir le .dmg",
                        "Quit MediaStar and open the .dmg",
                    )
                } else {
                    tr(
                        "Quitter MediaStar et installer",
                        "Quit MediaStar and install",
                    )
                };
                if ui.button(label).clicked() {
                    match install(path, sha256) {
                        Ok(()) => out.quit = true,
                        Err(e) => {
                            next = Some(State::Available {
                                release: release.clone(),
                                error: Some(format!(
                                    "{} : {e}",
                                    tr("Installation impossible", "Could not install")
                                )),
                            })
                        }
                    }
                }
            }
        }
        if let Some(s) = next {
            self.state = s;
        }
        if check_now {
            self.check(&ctx, false);
        }
    }
}

/// Notes de la release, à lire avant de télécharger.
fn notes(ui: &mut egui::Ui, release: &Release) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(8.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if release.notes.trim().is_empty() {
                        ui.label(
                            RichText::new(tr(
                                "Pas de notes pour cette version.",
                                "No notes for this version.",
                            ))
                            .color(theme::TEXT_DIM),
                        );
                    } else {
                        star_ui::help::markdown(ui, &release.notes);
                    }
                });
        });
    ui.hyperlink_to(
        tr("Voir la release sur GitHub", "See the release on GitHub"),
        &release.page,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"[
        {"tag_name":"mediastar-v0.1.0","prerelease":true,"draft":false,"body":"pré","html_url":"p","assets":[]},
        {"tag_name":"cuestar-v9.0.0","prerelease":false,"draft":false,"body":"","html_url":"c","assets":[]},
        {"tag_name":"mediastar-v0.0.10","prerelease":false,"draft":false,"body":"Notes 0.0.10","html_url":"https://x/r10",
         "assets":[
            {"name":"MediaStar-0.0.10-windows-x64-portable.zip","browser_download_url":"https://x/zip","size":3},
            {"name":"MediaStar-0.0.10-windows-x64-setup.exe","browser_download_url":"https://x/exe","size":5,"digest":"sha256:ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789"}
         ]},
        {"tag_name":"mediastar-v0.0.9","prerelease":false,"draft":false,"body":"","html_url":"r9","assets":[]},
        {"tag_name":"mediastar-v0.2.0","prerelease":false,"draft":true,"body":"","html_url":"d","assets":[]}
    ]"#;

    #[test]
    fn versions_compare_number_by_number() {
        assert!(Version::parse("0.0.10").unwrap() > Version::parse("0.0.9").unwrap());
        assert!(Version::parse("0.1.0").unwrap() > Version::parse("0.0.99").unwrap());
        assert_eq!(Version::parse("1.2.3").unwrap().to_string(), "1.2.3");
        for bad in ["0.0", "0.0.4-beta", "0.0.4.1", "v0.0.4", "", "0..4"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn newest_skips_drafts_prereleases_and_other_apps() {
        let r = newest(JSON, Version(0, 0, 4), Some("-windows-x64-setup.exe"))
            .unwrap()
            .unwrap();
        assert_eq!(r.version, Version(0, 0, 10));
        assert_eq!(r.notes, "Notes 0.0.10");
        assert_eq!(r.page, "https://x/r10");
        let a = r.asset.unwrap();
        assert_eq!(
            (a.name.as_str(), a.url.as_str(), a.size),
            ("MediaStar-0.0.10-windows-x64-setup.exe", "https://x/exe", 5)
        );
        assert_eq!(
            a.sha256.as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
    }

    /// Interroge le vrai GitHub : `cargo test -p mediastar -- --ignored`.
    #[test]
    #[ignore]
    fn live_github() {
        let body = agent()
            .get(RELEASES_URL)
            .set("Accept", "application/vnd.github+json")
            .call()
            .unwrap()
            .into_string()
            .unwrap();
        let r = newest(&body, Version(0, 0, 1), Some("-windows-x64-setup.exe"))
            .unwrap()
            .unwrap();
        assert!(r.version >= Version(0, 0, 3));
        let a = r.asset.unwrap();
        assert!(
            a.size > 1_000_000 && a.sha256.as_ref().is_some_and(|h| h.len() == 64),
            "{a:?}"
        );
        println!("{} {} {}", r.version, a.name, a.size);
    }

    /// Télécharge le vrai installeur et vérifie taille et SHA-256 ; un octet d'empreinte faux
    /// doit faire échouer. `cargo test -p mediastar live_download -- --ignored`.
    #[test]
    #[ignore]
    fn live_download() {
        let body = agent()
            .get(RELEASES_URL)
            .call()
            .unwrap()
            .into_string()
            .unwrap();
        let asset = newest(&body, Version(0, 0, 1), Some("-windows-x64-setup.exe"))
            .unwrap()
            .unwrap()
            .asset
            .unwrap();
        let new = |a: &Asset| Download {
            total: a.size,
            done: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            result: Mutex::new(None),
        };
        let ctx = egui::Context::default();
        let path = download(&asset, &new(&asset), &ctx).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), asset.size);
        let mut bad = asset.clone();
        bad.sha256 = Some("0".repeat(64));
        assert!(download(&bad, &new(&bad), &ctx).is_err());
        assert!(!path.with_extension("exe.part").exists());
    }

    #[test]
    fn nothing_newer_and_missing_asset() {
        assert_eq!(
            newest(JSON, Version(0, 0, 10), Some("-windows-x64-setup.exe")).unwrap(),
            None
        );
        let r = newest(JSON, Version(0, 0, 4), Some("-macos-intel.dmg"))
            .unwrap()
            .unwrap();
        assert_eq!(r.asset, None);
        assert!(newest("pas du json", Version(0, 0, 4), None).is_err());
    }

    #[test]
    fn digest_must_be_a_full_sha256_and_asset_uploaded() {
        let json = |digest: &str, state: &str| {
            format!(
                r#"[{{"tag_name":"mediastar-v0.0.10","body":"","html_url":"p","assets":[{{"name":"MediaStar-0.0.10-windows-x64-setup.exe","browser_download_url":"https://github.com/x","size":5,"digest":"{digest}","state":"{state}"}}]}}]"#
            )
        };
        let get = |j: String| {
            newest(&j, Version(0, 0, 4), Some("-windows-x64-setup.exe"))
                .unwrap()
                .unwrap()
                .asset
        };
        let full = "A".repeat(64);
        assert_eq!(
            get(json(&format!("sha256:{full}"), "uploaded"))
                .unwrap()
                .sha256,
            Some("a".repeat(64))
        );
        assert_eq!(
            get(json("sha256:abcdef", "uploaded")).unwrap().sha256,
            None,
            "empreinte tronquée"
        );
        assert_eq!(
            get(json(&format!("md5:{full}"), "uploaded"))
                .unwrap()
                .sha256,
            None
        );
        assert_eq!(
            get(json(&format!("sha256:{full}"), "new")),
            None,
            "envoi pas fini"
        );
    }

    #[test]
    fn install_refuses_a_changed_file() {
        let dir = std::env::temp_dir().join(format!("mediastar-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.bin");
        std::fs::write(&path, b"abc").unwrap();
        let good = sha256_of(&b"abc"[..]).unwrap();
        assert_eq!(
            good,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(lock_and_verify(&path, &"0".repeat(64)).is_err());
        assert!(lock_and_verify(&path, &good).is_ok());
        // Gardé ouvert sans partage en écriture : on ne peut plus le modifier (Windows).
        #[cfg(windows)]
        assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
        *LOCKED.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
