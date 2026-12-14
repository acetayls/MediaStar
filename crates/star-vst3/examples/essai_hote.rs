//! Essai de bout en bout : scan des plugins installés, puis un hôte qui charge un plugin
//! et traite une impulsion. `cargo run -p star-vst3 --example essai_hote [nom du plugin]`

use std::time::{Duration, Instant};

use star_vst3::client::{Health, PlugPort, PluginHost};
use star_vst3::protocol::{FromHost, SlotState, ToHost};

fn main() {
    if let Some(code) = star_vst3::run_child_if_requested() {
        std::process::exit(code);
    }
    let exe = std::env::current_exe().unwrap();
    let t = Instant::now();
    let res = star_vst3::scan::scan(&exe, None, &[], |_, _| {});
    println!(
        "scan : {} plugins en {:?}, {} écartés",
        res.plugins.len(),
        t.elapsed(),
        res.failed.len()
    );
    for p in &res.plugins {
        println!("  {} — {} [{}]", p.vendor, p.name, p.category);
    }
    let wanted = std::env::args().nth(1).unwrap_or_else(|| "Room".into());
    let Some(info) = res.plugins.iter().find(|p| p.name.contains(&wanted)) else {
        println!("plugin « {wanted} » absent");
        return;
    };
    let sr = 48000;
    let mut host = PluginHost::spawn(
        &exe,
        "essai",
        4,
        0,
        sr,
        4096,
        std::sync::Arc::new(|l: Option<&str>| {
            if let Some(l) = l {
                eprintln!("hôte : {l}")
            }
        }),
    )
    .unwrap();
    let t = Instant::now();
    while host.health() == Health::Starting {
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("hôte prêt en {:?} : {:?}", t.elapsed(), host.health());
    host.send(&ToHost::Load {
        slot: 0,
        plugin: Some(info.to_ref()),
        state: SlotState::default(),
    });
    let loaded = loop {
        if let Some(m) = host
            .poll()
            .into_iter()
            .find(|m| matches!(m, FromHost::Loaded { .. }))
        {
            break m;
        }
        assert!(
            t.elapsed() < Duration::from_secs(20),
            "pas de réponse : {:?}",
            host.health()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    println!("{loaded:?}");
    let mut port = PlugPort::new(host.link(), sr);
    let block = 256;
    let mut energy_after = 0.0f64;
    let mut first_wet = None;
    let blocks = sr as usize / block * 2;
    let start = Instant::now();
    for b in 0..blocks {
        let mut bus = vec![0.0f32; block * 2];
        if b == 10 {
            bus[0] = 1.0;
            bus[1] = 1.0;
        }
        port.process(&mut bus);
        if port.link().is_wet() && first_wet.is_none() {
            first_wet = Some(b);
        }
        if b > 12 {
            energy_after += bus.iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
        }
        // Rythme d'une vraie carte son.
        let due = start + Duration::from_secs_f64((b + 1) as f64 * block as f64 / sr as f64);
        if let Some(d) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(d);
        }
    }
    println!(
        "son traité dès le bloc {:?}, blocs en retard {}, latence {} images, énergie de la queue {:.4}",
        first_wet,
        port.link().late_blocks(),
        port.link().latency(),
        energy_after
    );
    // Contournement : la queue s'arrête, le son direct passe.
    port.link().set_bypass(1);
    std::thread::sleep(Duration::from_millis(100));
    // Plantage de l'hôte : le son direct doit continuer sans attendre.
    port.link().set_bypass(0);
    let _ = std::process::Command::new("kill")
        .arg("-9")
        .arg(host.pid().to_string())
        .status();
    let t = Instant::now();
    let mut dry_ok = 0;
    for _ in 0..40 {
        let mut bus = vec![0.5f32; block * 2];
        port.process(&mut bus);
        if !port.link().is_wet() && bus[block * 2 - 1] == 0.5 {
            dry_ok += 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut seen = Health::Running;
    while t.elapsed() < Duration::from_secs(5) {
        seen = host.health();
        if matches!(seen, Health::Dead(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!(
        "après plantage : {dry_ok}/40 blocs en son direct, état {:?} vu en {:?}",
        seen,
        t.elapsed()
    );
    host.stop();
    println!("arrêté");
}
