//! État partagé entre la console, l'OSC, la capture et les clients web.
//!
//! Chaque changement devient un événement JSON numéroté. Les clients WebSocket et ceux en
//! long-polling attendent sur la même condition et reçoivent les événements qu'ils n'ont pas vus.
//! Les niveaux des vu-mètres ne passent pas par la file : seul le dernier relevé compte.

use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use crate::config::Config;

/// Événements gardés pour les clients en retard ; au-delà, ils rechargent tout l'état.
const KEEP: usize = 4000;

#[derive(Default)]
pub struct Meters {
    /// 0 à 100 par voie d'entrée et par mix.
    pub inch: Vec<u8>,
    pub mix: Vec<u8>,
    /// Stéréo (main) quand la console l'envoie : 0 à 100, `None` sinon.
    pub st: Option<u8>,
    /// Augmente à chaque relevé.
    pub seq: u64,
}

#[derive(Default, Clone)]
pub struct YamahaStatus {
    pub connected: bool,
    pub model: String,
    pub error: String,
    pub last_error_line: String,
}

/// État d'une voie de micro HF, commun aux marques (voir wireless.rs). Envoyé à la page avec
/// les vu-mètres.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Mic {
    /// Récepteur (index dans `wireless` des réglages) et voie (1 à 4).
    pub rx: usize,
    pub ch: u32,
    pub brand: &'static str,
    pub model: String,
    pub name: String,
    /// Le récepteur répond.
    pub online: bool,
    /// Un émetteur est reçu.
    pub tx: bool,
    /// Fréquence en kHz (0 : inconnue).
    pub freq: u32,
    /// Pile : pourcentage, barres (0 à 5) et minutes restantes, quand le récepteur les donne.
    pub bat: Option<u8>,
    pub bars: Option<u8>,
    pub mins: Option<u32>,
    /// Niveaux HF des antennes A et B, 0 à 100 ; antenne active (1, 2 ; 0 inconnue).
    pub rf_a: u8,
    pub rf_b: u8,
    pub ant: u8,
    /// Niveaux en dBm (Shure) quand ils sont connus.
    pub dbm_a: Option<i32>,
    pub dbm_b: Option<i32>,
    /// Audio : niveau et crête, 0 à 100 (0 = −50 dB, 100 = pleine échelle).
    pub af: u8,
    pub peak: u8,
    pub mute: bool,
    /// Alertes : low_bat, low_rf, af_peak, rx_mute, tx_mute, rf_mute, interference, encryption.
    pub warn: Vec<&'static str>,
    /// Couleur de fond choisie pour cette voie (« #rrggbb », vide : aucune).
    pub bg: String,
    /// Adresse du récepteur (pour l'en-tête de son cadre sur la tablette).
    pub host: String,
}

/// État de la liaison avec un récepteur HF (onglet « Micros HF » de la fenêtre du PC) : ce
/// qu'on ne voit pas dans les voies tant que le récepteur n'a jamais répondu.
#[derive(Clone, Debug)]
pub struct RxStatus {
    pub online: bool,
    /// Pourquoi : « connexion en cours », « injoignable (…) », « en ligne »…
    pub detail: String,
    /// Depuis quand l'état est celui-ci.
    pub since: Instant,
}

/// Un point de la courbe d'un micro HF (une mesure par seconde).
#[derive(Clone, Copy, Debug)]
struct MicPoint {
    /// Secondes depuis le lancement d'OldStar.
    t: u64,
    /// Pile en % (barres × 20 à défaut), −1 si inconnue.
    bat: i16,
    rf_a: u8,
    rf_b: u8,
    af: u8,
}

/// Durée gardée pour la courbe des micros : 30 minutes à un point par seconde.
const MIC_HISTORY: usize = 1800;

#[derive(Default)]
struct State {
    seq: u64,
    events: VecDeque<(u64, Value)>,
    /// Dernière valeur connue de chaque paramètre de la console : (adresse, x, y) → (valeur, texte).
    params: HashMap<(String, u32, u32), (Value, String)>,
    yamaha: YamahaStatus,
    /// Retour d'état OSC : (cible, adresse) → valeur.
    osc_values: HashMap<(usize, String), Value>,
    osc_alive: Vec<bool>,
    meters: Meters,
    mics: Vec<Mic>,
    rx_status: HashMap<usize, RxStatus>,
    mic_hist: HashMap<(usize, u32), VecDeque<MicPoint>>,
    /// État de JingleStar (OSCQuery), tel que la page l'affiche.
    jingle: Value,
}

pub struct Hub {
    pub config: RwLock<Config>,
    pub config_path: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
    /// Lignes à envoyer à la console (le client Yamaha les lit).
    pub yamaha_tx: Mutex<Option<Sender<crate::yamaha::Out>>>,
    /// Idem pour le fil de la M32 : les deux fils tournent, seul celui de la console choisie agit.
    pub m32_tx: Mutex<Option<Sender<crate::yamaha::Out>>>,
    /// Augmente quand les réglages de la console changent : elle se reconnecte.
    pub generation: AtomicU64,
    /// Augmente quand la liste des récepteurs HF change : ils se reconnectent.
    pub wireless_generation: AtomicU64,
    started: Instant,
    pub ws_clients: AtomicUsize,
    poll_clients: Mutex<HashMap<String, Instant>>,
}

impl Hub {
    pub fn new(config: Config, config_path: PathBuf) -> Self {
        Self {
            config: RwLock::new(config),
            config_path,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            yamaha_tx: Mutex::new(None),
            m32_tx: Mutex::new(None),
            generation: AtomicU64::new(0),
            wireless_generation: AtomicU64::new(0),
            started: Instant::now(),
            ws_clients: AtomicUsize::new(0),
            poll_clients: Mutex::new(HashMap::new()),
        }
    }

    pub fn cfg(&self) -> Config {
        self.config.read().map(|c| c.clone()).unwrap_or_default()
    }

    fn push_locked(&self, s: &mut State, ev: Value) {
        s.seq += 1;
        let seq = s.seq;
        s.events.push_back((seq, ev));
        while s.events.len() > KEEP {
            s.events.pop_front();
        }
    }

    pub fn push(&self, ev: Value) {
        if let Ok(mut s) = self.state.lock() {
            self.push_locked(&mut s, ev);
        }
        self.changed.notify_all();
    }

    /// Valeur d'un paramètre de la console ; n'émet un événement que si elle change.
    pub fn set_param(&self, addr: &str, x: u32, y: u32, v: Value, text: Option<String>) {
        if let Ok(mut s) = self.state.lock() {
            let key = (addr.to_string(), x, y);
            let old = s.params.get(&key).cloned();
            let text = text
                .or_else(|| old.as_ref().filter(|o| o.0 == v).map(|o| o.1.clone()))
                .unwrap_or_default();
            if old.as_ref() == Some(&(v.clone(), text.clone())) {
                return;
            }
            s.params.insert(key, (v.clone(), text.clone()));
            self.push_locked(
                &mut s,
                json!({ "e": "p", "a": addr, "x": x, "y": y, "v": v, "s": text }),
            );
        }
        self.changed.notify_all();
    }

    /// Renvoie aux pages la valeur connue d'un paramètre, même inchangée : un ordre refusé ou
    /// perdu (console coupée) ne laisse pas la tablette afficher une valeur jamais appliquée.
    pub fn resend_param(&self, addr: &str, x: u32, y: u32) {
        if let Ok(mut s) = self.state.lock() {
            if let Some((v, text)) = s.params.get(&(addr.to_string(), x, y)).cloned() {
                self.push_locked(
                    &mut s,
                    json!({ "e": "p", "a": addr, "x": x, "y": y, "v": v, "s": text }),
                );
            }
        }
        self.changed.notify_all();
    }

    pub fn yamaha_status(&self) -> YamahaStatus {
        self.state
            .lock()
            .map(|s| s.yamaha.clone())
            .unwrap_or_default()
    }

    /// Envoie un ordre au fil de la console actuellement choisie.
    pub fn send_console(&self, o: crate::yamaha::Out) {
        let slot = match self.cfg().console {
            crate::config::ConsoleKind::Yamaha => &self.yamaha_tx,
            crate::config::ConsoleKind::M32 => &self.m32_tx,
            crate::config::ConsoleKind::None => return,
        };
        if let Ok(tx) = slot.lock() {
            if let Some(tx) = tx.as_ref() {
                let _ = tx.send(o);
            }
        }
    }

    pub fn set_yamaha_status(&self, f: impl FnOnce(&mut YamahaStatus)) {
        if let Ok(mut s) = self.state.lock() {
            let before = s.yamaha.clone();
            f(&mut s.yamaha);
            let y = s.yamaha.clone();
            if before.connected != y.connected || before.model != y.model || before.error != y.error
            {
                self.push_locked(&mut s, json!({ "e": "ys", "connected": y.connected, "model": y.model, "error": y.error }));
            } else {
                return;
            }
        }
        self.changed.notify_all();
    }

    pub fn set_osc_value(&self, target: usize, addr: &str, v: Value) {
        if let Ok(mut s) = self.state.lock() {
            let key = (target, addr.to_string());
            if s.osc_values.get(&key) == Some(&v) {
                return;
            }
            s.osc_values.insert(key, v.clone());
            self.push_locked(&mut s, json!({ "e": "of", "t": target, "a": addr, "v": v }));
        }
        self.changed.notify_all();
    }

    pub fn set_osc_alive(&self, alive: Vec<bool>) {
        if let Ok(mut s) = self.state.lock() {
            if s.osc_alive == alive {
                return;
            }
            s.osc_alive = alive.clone();
            self.push_locked(&mut s, json!({ "e": "os", "alive": alive }));
        }
        self.changed.notify_all();
    }

    pub fn set_meters(&self, inch: Option<(usize, Vec<u8>)>, mix: Option<(usize, Vec<u8>)>) {
        if let Ok(mut s) = self.state.lock() {
            let m = &mut s.meters;
            for (dst, src) in [(&mut m.inch, inch), (&mut m.mix, mix)] {
                if let Some((start, vals)) = src {
                    if dst.len() < start + vals.len() {
                        dst.resize(start + vals.len(), 0);
                    }
                    dst[start..start + vals.len()].copy_from_slice(&vals);
                }
            }
            m.seq += 1;
        }
        self.changed.notify_all();
    }

    /// Vu-mètre du stéréo (main L/R, le plus fort des deux).
    pub fn set_main_meter(&self, pct: u8) {
        if let Ok(mut s) = self.state.lock() {
            s.meters.st = Some(pct);
            s.meters.seq += 1;
        }
        self.changed.notify_all();
    }

    /// Relevé des vu-mètres (et des micros HF) s'il est plus récent que `seen`.
    pub fn meters_since(&self, seen: u64) -> Option<(u64, Value)> {
        let cfg = self.cfg();
        let s = self.state.lock().ok()?;
        (s.meters.seq > seen).then(|| {
            (
                s.meters.seq,
                json!({ "i": s.meters.inch, "m": s.meters.mix, "s": s.meters.st, "w": colored(&s.mics, &cfg) }),
            )
        })
    }

    /// Change l'état d'une voie de micro (créée au besoin) ; la page le reçoit au relevé suivant.
    pub fn update_mic(&self, rx: usize, ch: u32, f: impl FnOnce(&mut Mic)) {
        if let Ok(mut s) = self.state.lock() {
            let i = match s.mics.iter().position(|m| m.rx == rx && m.ch == ch) {
                Some(i) => i,
                None => {
                    s.mics.push(Mic {
                        rx,
                        ch,
                        ..Default::default()
                    });
                    s.mics.sort_by_key(|m| (m.rx, m.ch));
                    s.mics
                        .iter()
                        .position(|m| m.rx == rx && m.ch == ch)
                        .unwrap_or(0)
                }
            };
            f(&mut s.mics[i]);
            s.meters.seq += 1;
        }
        self.changed.notify_all();
    }

    /// Toutes les voies d'un récepteur (pour le marquer hors ligne).
    pub fn update_rx(&self, rx: usize, f: impl Fn(&mut Mic)) {
        if let Ok(mut s) = self.state.lock() {
            s.mics.iter_mut().filter(|m| m.rx == rx).for_each(f);
            s.meters.seq += 1;
        }
        self.changed.notify_all();
    }

    /// Oublie les micros (nouvelle liste de récepteurs).
    pub fn clear_mics(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.mics.clear();
            s.rx_status.clear();
            s.mic_hist.clear();
            s.meters.seq += 1;
        }
        self.changed.notify_all();
    }

    /// Note l'état de la liaison avec le récepteur `rx` (inchangé si c'est déjà le même).
    pub fn set_rx_status(&self, rx: usize, online: bool, detail: &str) {
        if let Ok(mut s) = self.state.lock() {
            match s.rx_status.get_mut(&rx) {
                Some(st) if st.online == online && st.detail == detail => {}
                Some(st) => {
                    if st.online != online {
                        st.since = Instant::now();
                    }
                    st.online = online;
                    st.detail = detail.to_string();
                }
                None => {
                    s.rx_status.insert(
                        rx,
                        RxStatus {
                            online,
                            detail: detail.to_string(),
                            since: Instant::now(),
                        },
                    );
                }
            }
        }
    }

    /// Ajoute un point à la courbe de chaque micro en ligne (appelé une fois par seconde).
    pub fn record_mics(&self) {
        let t = self.started.elapsed().as_secs();
        let Ok(mut s) = self.state.lock() else { return };
        let points: Vec<((usize, u32), MicPoint)> = s
            .mics
            .iter()
            .filter(|m| m.online)
            .map(|m| {
                let bat = if m.tx {
                    m.bat
                        .map(i16::from)
                        .or(m.bars.map(|b| i16::from(b) * 20))
                        .unwrap_or(-1)
                } else {
                    -1
                };
                let (rf_a, rf_b, af) = if m.tx {
                    (m.rf_a, m.rf_b, m.af)
                } else {
                    (0, 0, 0)
                };
                (
                    (m.rx, m.ch),
                    MicPoint {
                        t,
                        bat,
                        rf_a,
                        rf_b,
                        af,
                    },
                )
            })
            .collect();
        for (k, p) in points {
            let h = s.mic_hist.entry(k).or_default();
            h.push_back(p);
            while h.len() > MIC_HISTORY {
                h.pop_front();
            }
        }
    }

    /// Courbes des micros pour la page : les points plus récents que `since` (secondes), un
    /// tableau par grandeur (t : temps, b : pile, a et c : antennes A et B, f : audio).
    pub fn mic_history(&self, since: Option<u64>) -> Value {
        let now = self.started.elapsed().as_secs();
        let Ok(s) = self.state.lock() else {
            return json!({ "now": now, "series": [] });
        };
        let mut keys: Vec<&(usize, u32)> = s.mic_hist.keys().collect();
        keys.sort();
        let series: Vec<Value> = keys
            .into_iter()
            .map(|k| {
                let pts: Vec<&MicPoint> = s.mic_hist[k]
                    .iter()
                    .filter(|p| since.is_none_or(|x| p.t > x))
                    .collect();
                json!({
                    "k": format!("{}-{}", k.0, k.1),
                    "t": pts.iter().map(|p| p.t).collect::<Vec<_>>(),
                    "b": pts.iter().map(|p| p.bat).collect::<Vec<_>>(),
                    "a": pts.iter().map(|p| p.rf_a).collect::<Vec<_>>(),
                    "c": pts.iter().map(|p| p.rf_b).collect::<Vec<_>>(),
                    "f": pts.iter().map(|p| p.af).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({ "now": now, "series": series })
    }

    pub fn set_jingle(&self, v: Value) {
        if let Ok(mut s) = self.state.lock() {
            if s.jingle != v {
                s.jingle = v;
            }
        }
    }

    pub fn jingle(&self) -> Value {
        self.state
            .lock()
            .map(|s| s.jingle.clone())
            .unwrap_or(Value::Null)
    }

    pub fn rx_status(&self, rx: usize) -> Option<RxStatus> {
        self.state.lock().ok()?.rx_status.get(&rx).cloned()
    }

    pub fn mics(&self) -> Vec<Mic> {
        let cfg = self.cfg();
        self.state
            .lock()
            .map(|s| colored(&s.mics, &cfg))
            .unwrap_or_default()
    }

    /// Monte (`delta` = −1) ou descend (+1) un récepteur dans la liste, et l'enregistre. Les
    /// liaisons sont relancées : elles sont repérées par leur position.
    pub fn move_receiver(&self, i: usize, delta: isize) -> Result<(), String> {
        let mut cfg = self.cfg();
        let j = i as isize + delta;
        if i >= cfg.wireless.len() || j < 0 || j as usize >= cfg.wireless.len() {
            return Ok(());
        }
        cfg.wireless.swap(i, j as usize);
        cfg.save(&self.config_path)?;
        self.replace_config(cfg);
        Ok(())
    }

    /// Change la couleur de fond d'une voie de micro (`hex` vide : aucune) et l'enregistre. Rien
    /// n'est relancé : les récepteurs restent connectés et la tablette la reçoit au relevé suivant.
    pub fn set_mic_color(&self, rx: usize, ch: u32, hex: &str) -> Result<(), String> {
        let cfg = {
            let mut cur = self
                .config
                .write()
                .map_err(|_| "config verrouillée".to_string())?;
            let r = cur.wireless.get_mut(rx).ok_or("récepteur inconnu")?;
            let i = ch.saturating_sub(1) as usize;
            if r.colors.len() <= i {
                r.colors.resize(i + 1, String::new());
            }
            r.colors[i] = hex.to_string();
            cur.clone()
        };
        if let Ok(mut s) = self.state.lock() {
            s.meters.seq += 1;
        }
        self.changed.notify_all();
        cfg.save(&self.config_path)
    }

    /// Événements après `since` ; `None` si une partie a été oubliée (le client doit tout recharger).
    pub fn events_since(&self, since: u64) -> Option<(u64, Vec<Value>)> {
        let s = self.state.lock().ok()?;
        if since > s.seq {
            return None;
        }
        if let Some((first, _)) = s.events.front() {
            if since + 1 < *first && since < s.seq {
                return None;
            }
        }
        let evs = s
            .events
            .iter()
            .filter(|(n, _)| *n > since)
            .map(|(_, e)| e.clone())
            .collect();
        Some((s.seq, evs))
    }

    /// Attend un nouvel événement (ou un relevé des vu-mètres si `meters` est donné).
    pub fn wait(&self, since: u64, meters: Option<u64>, timeout: Duration) {
        let Ok(guard) = self.state.lock() else { return };
        let _ = self.changed.wait_timeout_while(guard, timeout, |s| {
            s.seq <= since && meters.is_none_or(|m| s.meters.seq <= m)
        });
    }

    /// Tout l'état, pour un client qui arrive (ou qui a trop de retard).
    pub fn snapshot(&self) -> Value {
        let cfg = self.cfg();
        let s = match self.state.lock() {
            Ok(s) => s,
            Err(_) => return json!({}),
        };
        let params: Vec<Value> = s
            .params
            .iter()
            .map(|((a, x, y), (v, t))| json!([a, x, y, v, t]))
            .collect();
        let osc: Vec<Value> = s
            .osc_values
            .iter()
            .map(|((t, a), v)| json!([t, a, v]))
            .collect();
        let targets: Vec<Value> = cfg
            .osc
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "jingle": t.prefix.trim().trim_matches('/').eq_ignore_ascii_case("jinglestar"),
                    "buttons": t.buttons.iter().map(|b| json!({ "label": default_label(&b.label), "style": b.style, "wide": b.wide })).collect::<Vec<_>>(),
                    "feedback": t.feedback.iter().map(|f| json!({ "a": f.address, "label": default_label(&f.label) })).collect::<Vec<_>>(),
                })
            })
            .collect();
        let windows: Vec<Value> = cfg
            .windows
            .iter()
            .map(|w| json!({ "name": default_label(&w.name), "fps": w.fps, "zones": w.zones.iter().map(|z| json!({ "name": default_label(&z.name), "w": z.w, "h": z.h })).collect::<Vec<_>>() }))
            .collect();
        json!({
            "seq": s.seq,
            "lang": if cfg.language == star_core::i18n::Lang::En { "en" } else { "fr" },
            // Bloc « yamaha » : la console choisie, quelle qu'elle soit (la page ne fait pas la
            // différence ; la M32 est traduite en paramètres Yamaha par midas.rs).
            "yamaha": match cfg.console {
                crate::config::ConsoleKind::Yamaha => {
                    // DM3 : ni vu-mètres ni EQ par le réseau, la page ne les propose pas.
                    let dm3 = crate::config::is_dm3(&cfg.yamaha.model, &s.yamaha.model);
                    json!({
                        "kind": "yamaha",
                        "enabled": cfg.yamaha.enabled,
                        "connected": s.yamaha.connected, "model": s.yamaha.model, "error": s.yamaha.error,
                        "channels": cfg.yamaha.channels, "mixes": cfg.yamaha.mixes,
                        "freq_scale": cfg.yamaha.freq_scale, "q_scale": cfg.yamaha.q_scale,
                        "meters": cfg.meters().0 && !dm3,
                        "meter_fps": cfg.meters().1,
                        "eq": !dm3 && !crate::config::is_ql1(&cfg.yamaha.model, &s.yamaha.model),
                        "dm3": dm3,
                        "master": true,
                        "mute_groups": if dm3 { crate::yamaha::MUTE_GROUPS } else { crate::yamaha::MUTE_MASTERS },
                        "mute_addr": if dm3 { crate::yamaha::MUTE } else { crate::yamaha::MUTE_MASTER },
                        // Protocole de base des CL/QL : DCA, CUE, gain de préampli, pan, dynamique.
                        "extras": !dm3,
                        "dcas": if dm3 { 0 } else { crate::yamaha::DCAS },
                    })
                }
                crate::config::ConsoleKind::None => json!({ "kind": "none", "enabled": false, "connected": false, "model": "", "error": "", "channels": 0, "mixes": 0, "meters": false, "meter_fps": 1 }),
                crate::config::ConsoleKind::M32 => json!({
                    "kind": "m32",
                    "enabled": true,
                    "connected": s.yamaha.connected, "model": s.yamaha.model, "error": s.yamaha.error,
                    "channels": cfg.m32.channels, "mixes": cfg.m32.buses,
                    "freq_scale": crate::midas::FREQ_SCALE, "q_scale": crate::midas::Q_SCALE,
                    "master": true,
                    "meters": cfg.meters().0,
                    "meter_fps": cfg.meters().1,
                    // Le stéréo a son vu-mètre (/meters/2, indices 22 et 23).
                    "st_meter": cfg.meters().0,
                }),
            },
            "params": params,
            "targets": targets,
            "osc": osc,
            "osc_alive": s.osc_alive,
            "windows": windows,
            "free_windows": cfg.free_windows && crate::capture::AVAILABLE,
            "wireless": cfg.wireless.iter().filter(|r| r.enabled && !r.host.trim().is_empty()).count(),
            // Onglet de l'émulateur de Companion ; adresse vide : la page prend celle du PC.
            "companion": if cfg.companion.show {
                json!({ "host": cfg.companion.clean_host(), "port": if cfg.companion.port == 0 { 8000 } else { cfg.companion.port } })
            } else {
                Value::Null
            },
        })
    }

    /// Note qu'un client en long-polling est passé (pour compter les clients sur le PC).
    pub fn poll_seen(&self, who: String) {
        if let Ok(mut p) = self.poll_clients.lock() {
            p.insert(who, Instant::now());
            p.retain(|_, t| t.elapsed() < Duration::from_secs(30));
        }
    }

    pub fn poll_count(&self) -> usize {
        self.poll_clients
            .lock()
            .map(|p| {
                p.values()
                    .filter(|t| t.elapsed() < Duration::from_secs(30))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Nouvelle config : prévient les clients et fait reconnecter la console.
    /// Nouveaux réglages. Seules les liaisons dont la partie a changé sont relancées : cocher
    /// une option du point d'accès ou ajouter un bouton OSC ne coupe ni la console ni les micros.
    pub fn replace_config(&self, c: Config) {
        let console = |c: &Config| serde_json::to_value((c.console, &c.yamaha, &c.m32)).ok();
        let kind_changed = self.cfg().console != c.console;
        let wireless = |c: &Config| {
            let mut w = c.wireless.clone();
            w.iter_mut().for_each(|r| r.colors.clear());
            serde_json::to_value(w).ok()
        };
        let (console_changed, wireless_changed) = match self.config.write() {
            Ok(mut cur) => {
                let changed = (console(&cur) != console(&c), wireless(&cur) != wireless(&c));
                *cur = c;
                changed
            }
            Err(_) => (true, true),
        };
        if kind_changed {
            // Autre console : on oublie les valeurs et l'état de la précédente.
            if let Ok(mut s) = self.state.lock() {
                s.params.clear();
                s.yamaha = YamahaStatus::default();
            }
        }
        if console_changed {
            self.generation.fetch_add(1, Ordering::Relaxed);
        }
        if wireless_changed {
            self.wireless_generation.fetch_add(1, Ordering::Relaxed);
        }
        self.push(json!({ "e": "cfg" }));
    }
}

/// Les voies de micro avec la couleur de fond que leur donnent les réglages.
fn colored(mics: &[Mic], cfg: &Config) -> Vec<Mic> {
    mics.iter()
        .cloned()
        .map(|mut m| {
            m.bg = cfg
                .wireless
                .get(m.rx)
                .map(|r| r.bg(m.ch))
                .unwrap_or_default();
            m.host = cfg
                .wireless
                .get(m.rx)
                .map(|r| r.host.trim().to_string())
                .unwrap_or_default();
            m
        })
        .collect()
}

/// Libellés des boutons et retours par défaut (écrits en français dans oldstar.json) : en
/// anglais si l'interface l'est. Un libellé changé à la main reste tel quel.
fn default_label(label: &str) -> &str {
    if !star_core::i18n::is_en() {
        return label;
    }
    match label {
        "En attente" => "Standby",
        "À l'écran" => "On screen",
        "Reste (s)" => "Remaining (s)",
        "Morceau" => "Track",
        "◀ Cue préc." => "◀ Prev cue",
        "Cue suiv. ▶" => "Next cue ▶",
        "Noir" => "Black",
        "Tout arrêter" => "Stop all",
        "Bloc-notes" => "Notepad",
        "Haut gauche" => "Top left",
        other => other,
    }
}

#[cfg(test)]
mod reload_tests {
    use super::*;

    /// Un réglage sans rapport (point d'accès) ne relance ni la console ni les micros.
    #[test]
    fn only_changed_links_restart() {
        let hub = Hub::new(
            Config::default(),
            std::env::temp_dir().join("oldstar-hub-test.json"),
        );
        let gens = |h: &Hub| {
            (
                h.generation.load(Ordering::Relaxed),
                h.wireless_generation.load(Ordering::Relaxed),
            )
        };
        let mut c = hub.cfg();
        c.hotspot.auto_start = !c.hotspot.auto_start;
        hub.replace_config(c.clone());
        assert_eq!(gens(&hub), (0, 0));
        c.yamaha.host = "10.0.0.9".into();
        hub.replace_config(c.clone());
        assert_eq!(gens(&hub), (1, 0));
        c.wireless.push(crate::config::WirelessRx {
            kind: crate::config::WirelessKind::Shure,
            host: "10.0.0.20".into(),
            port: 2202,
            enabled: true,
            colors: vec![],
        });
        hub.replace_config(c.clone());
        assert_eq!(gens(&hub), (1, 1));
        c.wireless[0].colors = vec!["#ff0000".into()];
        hub.replace_config(c);
        assert_eq!(gens(&hub), (1, 1), "une couleur ne relance rien");
    }
}
