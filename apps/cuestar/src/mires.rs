//! Mires de synchro et de stéréo, en graphes lavfi (image `out0`, son `out1`).
//!
//! Aucun texte par `drawtext` : le FFmpeg de Homebrew embarqué sur Mac est compilé sans
//! libfreetype et refuserait tout le graphe. Les chiffres sont des afficheurs 7 segments
//! faits de `drawbox` : même mire sur Mac, Windows et Linux, sans police à fournir.

/// Segments a b c d e f g allumés pour chaque chiffre (bit 0 = a).
const DIGITS: [u8; 10] = [
    0b011_1111, 0b000_0110, 0b101_1011, 0b100_1111, 0b110_0110, 0b110_1101, 0b111_1101, 0b000_0111,
    0b111_1111, 0b110_1111,
];
/// Lettre « p » (de 25p).
const LETTER_P: u8 = 0b111_0011;

/// Rectangles (x, y, l, h) des segments a à g d'un chiffre de hauteur `ch` en (x, y).
fn segments(x: i64, y: i64, ch: i64) -> [(i64, i64, i64, i64); 7] {
    let cw = ch * 11 / 20;
    let th = (ch / 7).max(1);
    let ym = (ch - th) / 2;
    [
        (x, y, cw, th),                     // a
        (x + cw - th, y, th, ym + th),      // b
        (x + cw - th, y + ym, th, ch - ym), // c
        (x, y + ch - th, cw, th),           // d
        (x, y + ym, th, ch - ym),           // e
        (x, y, th, ym + th),                // f
        (x, y + ym, cw, th),                // g
    ]
}

/// Largeur d'un caractère et de l'espace qui le suit.
fn advance(ch: i64) -> i64 {
    ch * 11 / 20 + ch / 4
}

fn rect(x: i64, y: i64, w: i64, h: i64, color: &str) -> String {
    format!("drawbox=x={x}:y={y}:w={w}:h={h}:c={color}:t=fill")
}

/// Glyphe fixe (masque de segments).
fn glyph(out: &mut Vec<String>, mask: u8, x: i64, y: i64, ch: i64, color: &str) {
    for (i, (sx, sy, sw, sh)) in segments(x, y, ch).into_iter().enumerate() {
        if mask & (1 << i) != 0 {
            out.push(rect(sx, sy, sw, sh, color));
        }
    }
}

/// Texte fixe : chiffres et « p ».
fn text(out: &mut Vec<String>, s: &str, x: i64, y: i64, ch: i64, color: &str) {
    for (k, c) in s.chars().enumerate() {
        let mask = match c {
            'p' => LETTER_P,
            c => DIGITS[c.to_digit(10).unwrap_or(8) as usize],
        };
        glyph(out, mask, x + k as i64 * advance(ch), y, ch, color);
    }
}

/// Chiffre variable : `value` est une expression du numéro d'image `n`, de 0 à 9.
fn digit(out: &mut Vec<String>, value: &str, x: i64, y: i64, ch: i64, color: &str) {
    for (i, (sx, sy, sw, sh)) in segments(x, y, ch).into_iter().enumerate() {
        // Segment éteint pour ces chiffres-là.
        let off: Vec<String> = (0..10)
            .filter(|d| DIGITS[*d] & (1 << i) == 0)
            .map(|d| format!("eq({value},{d})"))
            .collect();
        out.push(format!(
            "{}:enable='not({})'",
            rect(sx, sy, sw, sh, color),
            off.join("+")
        ));
    }
}

/// Nombre variable sur `places` chiffres (zéros de tête compris).
fn number(out: &mut Vec<String>, value: &str, places: u32, x: i64, y: i64, ch: i64, color: &str) {
    for k in 0..places {
        let p = 10i64.pow(places - 1 - k);
        let d = format!("mod(floor(({value})/{p}),10)");
        digit(out, &d, x + k as i64 * advance(ch), y, ch, color);
    }
}

/// Deux-points entre les champs du timecode ; renvoie la largeur occupée.
fn colon(out: &mut Vec<String>, x: i64, y: i64, ch: i64, color: &str) -> i64 {
    let th = (ch / 7).max(1);
    out.push(rect(x, y + ch * 3 / 10, th, th, color));
    out.push(rect(x, y + ch * 7 / 10 - th, th, th, color));
    th + ch / 4
}

/// Mire de synchro (inspirée des horloges de synchro broadcast) :
/// - cadran gradué d'une marque par image, aiguille qui fait un tour par seconde ;
/// - à l'image 0 de chaque seconde, flash rouge derrière le cadran et bip de 1 kHz à −12 dBFS
///   pendant une image, silence le reste du temps : le décalage son / image se lit d'un coup
///   d'œil (et d'oreille), une image perdue ou doublée se voit à l'aiguille ;
/// - cadran rond : une image déformée en ellipse trahit un mauvais format ;
/// - triangles verts au milieu des bords : un recadrage les rogne ;
/// - timecode et compteur d'images.
pub fn sync_graph(w: u32, h: u32, fps: u32) -> String {
    let s = h as f64 / 1080.0;
    let px = |v: f64| (v * s).round().max(1.0) as i64;
    let (w, h, f) = (w as i64, h as i64, fps as i64);
    let (cx, cy) = (w / 2, h / 2);
    let r = px(515.0);
    let even = |v: i64| v + v % 2;

    // Fond fixe, calculé une seule fois (trim) puis répété par loop : cadran, graduations,
    // chiffres du cadran, triangles. Rien de tout cela n'est recalculé à chaque image.
    let ring = px(14.0) as f64 / 2.0;
    let (tick_in, tick_out, tick_w) = (r as f64 * 0.90, r as f64 - ring * 2.0, px(4.0) as f64);
    let (tri_h, tri_w) = (px(75.0), px(45.0));
    let d = format!("hypot(X-{cx},Y-{cy})");
    // Angle calculé seulement dans l'anneau des graduations (if n'évalue que la branche prise).
    let tick = format!(
        "if(between({d},{tick_in},{tick_out}),lt(abs(st(1,(atan2(X-{cx},{cy}-Y)/(2*PI))*{f})-round(ld(1)))*2*PI*{d}/{f},{tick_w}),0)"
    );
    // Triangles du haut et du bas entre le cadran et le bord droit (le cadran touche presque
    // le haut et le bas de l'image).
    let tx = ((cx + r + w) / 2).min(w - tri_w);
    let tri = format!(
        "lt(Y,{tri_h})*lt(abs(X-{tx})*{tri_h},Y*{tri_w})+gt(Y,H-1-{tri_h})*lt(abs(X-{tx})*{tri_h},(H-1-Y)*{tri_w})+\
         lt(X,{tri_h})*lt(abs(Y-{cy})*{tri_h},X*{tri_w})+gt(X,W-1-{tri_h})*lt(abs(Y-{cy})*{tri_h},(W-1-X)*{tri_w})"
    );
    // Classe de chaque pixel : 3 triangle, 2 graduation, 1 anneau, 0 noir.
    let class =
        format!("if(gt({tri},0),3,if(lt(abs({d}-{r}),{ring}),1,if(lt({d},{r}),2*{tick},0)))");
    // Un seul plan calculé (la classe, en gris), mis en couleurs par une table.
    let color = |c: [u8; 4]| {
        format!(
            "'if(eq(val,3),{},if(eq(val,2),{},if(eq(val,1),{},{})))'",
            c[3], c[2], c[1], c[0]
        )
    };
    let mut fixed = vec![format!(
        "color=c=black:size={w}x{h}:rate={fps},format=gray,trim=end_frame=1,geq=lum='{class}',\
         format=rgb24,lutrgb=r={}:g={}:b={}",
        color([0, 85, 235, 90]),
        color([0, 85, 235, 200]),
        color([0, 85, 235, 30]),
    )];
    // Chiffres du cadran : chaque image jusqu'à 30 i/s, de 5 en 5 au-delà.
    let step = if fps <= 30 { 1 } else { 5 };
    let lh = px(52.0);
    let lr = r as f64 * 0.78;
    for k in (0..fps).step_by(step) {
        let a = 2.0 * std::f64::consts::PI * k as f64 / fps as f64;
        let label = k.to_string();
        let tw = advance(lh) * label.len() as i64 - lh / 4;
        let x = (cx as f64 + lr * a.sin()).round() as i64 - tw / 2;
        let y = (cy as f64 - lr * a.cos()).round() as i64 - lh / 2;
        text(&mut fixed, &label, x, y, lh, "white");
    }
    let fl = format!("{fps}p");
    let fh = px(90.0);
    let fw = advance(fh) * fl.len() as i64 - fh / 4;
    text(&mut fixed, &fl, cx - fw / 2, cy + r / 3, fh, "0xb0b0b0");
    fixed.push(format!(
        "format=yuv420p,loop=loop=-1:size=1,setpts=N/({fps}*TB)"
    ));

    // Flash : rouge dans la zone 4/3 autour du cadran, calculé une fois, posé seulement sur
    // l'image 0 de chaque seconde (overlay désactivé le reste du temps : rien à calculer).
    let fw43 = (h * 4 / 3).min(w);
    let x43 = (w - fw43) / 2;
    let flash = format!(
        "color=c=black:size={w}x{h}:rate={fps},format=rgba,trim=end_frame=1,\
         geq=r=255:g=0:b=0:a='255*between(X,{x43},{})*gte({d},{r}+{ring})',format=yuva420p",
        x43 + fw43 - 1
    );

    // Aiguille : chaîne de disques rouges qui se chevauchent, du centre vers l'extérieur,
    // déplacée d'un cran par image. Le disque est calculé une fois ; seules ses positions
    // changent (rotate sur toute l'aiguille coûtait un cœur de processeur à 60 i/s).
    let hl = r * 3 / 4;
    let dd = even(px(54.0));
    let discs = (2 * hl / dd).max(2);
    let disc = format!(
        "color=c=black:size={dd}x{dd}:rate={fps},format=rgba,trim=end_frame=1,\
         geq=r=255:g=0:b=34:a='255*lte(hypot(X-{c},Y-{c}),{c})',format=yuva420p,split={discs}",
        c = dd as f64 / 2.0 - 0.5
    );
    let mut top = Vec::new();
    // Timecode HH:MM:SS:FF en haut à gauche, compteur d'images en bas à gauche.
    let (th_, tx, ty) = (px(62.0), px(60.0), px(70.0));
    let mut x = tx;
    let fields = [
        format!("floor(n/{})", f * 3600),
        format!("mod(floor(n/{}),60)", f * 60),
        format!("mod(floor(n/{f}),60)"),
        format!("mod(n,{f})"),
    ];
    for (i, v) in fields.iter().enumerate() {
        number(&mut top, v, 2, x, ty, th_, "white");
        x += 2 * advance(th_);
        if i < 3 {
            x += colon(&mut top, x, ty, th_, "white");
        }
    }
    let ch = px(96.0);
    number(&mut top, "n", 6, px(160.0), h - px(150.0), ch, "white");

    // Position d'après le temps de l'image : le n d'overlay compte aussi les images du disque.
    let mut hand = String::new();
    let mut last = "v0".to_string();
    for k in 0..discs {
        let l = hl as f64 * k as f64 / (discs - 1) as f64;
        hand += &format!(
            "[{last}][d{k}]overlay=eof_action=repeat:x='{cx}-{h2}+{l}*sin(2*PI*mod(round(t*{f}),{f})/{f})':y='{cy}-{h2}-{l}*cos(2*PI*mod(round(t*{f}),{f})/{f})'[a{k}];",
            h2 = dd / 2
        );
        last = format!("a{k}");
    }
    let outs: String = (0..discs).map(|k| format!("[d{k}]")).collect();
    format!(
        "{}[fond];{flash}[flash];{disc}{outs};\
         [fond][flash]overlay=eof_action=repeat:enable='eq(mod(n,{f}),0)'[v0];\
         {hand}[{last}]{}[out0];{}",
        fixed.join(","),
        top.join(","),
        beep(fps),
    )
}

/// Bip de 1 kHz à −12 dBFS pendant la première image de chaque seconde, silence sinon.
fn beep(fps: u32) -> String {
    format!(
        "aevalsrc='if(lt(mod(t\\,1)\\,1/{fps})\\,0.251*sin(2*PI*1000*t)\\,0)':s=48000:c=stereo[out1]"
    )
}

/// Durée de chaque étape de la mire stéréo, en secondes (gauche, droite, les deux).
const STEP: u32 = 8;

/// Annonces « Son à gauche », « Son à droite », « Son à gauche et à droite », placées à 0, 8 et
/// 16 s d'une piste de 24 s (voix « gilles » de Piper, sous licence CC0).
const VOICE: &[u8] = include_bytes!("../assets/mires/voix-stereo.m4a");

/// Boucle de musique de 32 s, calculée une fois par `music` (test `regenerer_musique`) : la
/// calculer en direct, 48 000 fois par seconde, occupait un cœur de processeur.
const MUSIC: &[u8] = include_bytes!("../assets/mires/musique-stereo.m4a");

/// Mire stéréo, cycle de 24 s : à gauche seule, à droite seule, puis des deux côtés (le son
/// doit venir du centre). Chaque étape commence par son annonce, puis la musique continue du
/// même côté. À l'écran, la moitié qui doit sonner s'allume en vert, son enceinte émet des ondes ;
/// une barre suit l'étape.
pub fn stereo_graph(w: u32, h: u32) -> String {
    let fps = 25;
    let s = h as f64 / 1080.0;
    let px = |v: f64| (v * s).round().max(1.0) as i64;
    let (w, h) = (w as i64, h as i64);
    let cycle = 3 * STEP;
    let step = format!("floor(mod(t,{cycle})/{STEP})");
    let on = |k: &[u32]| {
        k.iter()
            .map(|k| format!("eq({step},{k})"))
            .collect::<Vec<_>>()
            .join("+")
    };
    // Écran coupé en deux : la moitié qui joue devient un aplat vert, son enceinte blanche émet
    // des ondes vers l'extérieur ; l'autre reste presque noire. La moitié gauche est calculée une
    // fois (classe de chaque pixel en gris), en deux couleurs (allumée, éteinte) ; la droite en
    // est le miroir.
    let hw = (w + 1) / 2;
    let rw = w - hw;
    let (cx, cy) = ((hw / 2 + px(60.0)) as f64, (h / 2) as f64);
    let p = |v: f64| v * s;
    let inside = |x: f64, y: f64, r: f64| format!("lte(hypot(X-{x},Y-{y}),{r})");
    let rim = |x: f64, y: f64, r: f64, t: f64| format!("lte(abs(hypot(X-{x},Y-{y})-{r}),{t})");
    let (woofer, tweeter) = ((cx, cy + p(80.0), p(105.0)), (cx, cy - p(130.0), p(42.0)));
    let body = format!(
        "lte(abs(X-{cx}),{})*lte(abs(Y-{cy}),{})",
        p(150.0),
        p(230.0)
    );
    let holes = format!(
        "{}+{}",
        inside(woofer.0, woofer.1, woofer.2),
        inside(tweeter.0, tweeter.1, tweeter.2)
    );
    let rims = format!(
        "{}+{}+{}",
        rim(woofer.0, woofer.1, woofer.2, p(8.0)),
        rim(tweeter.0, tweeter.1, tweeter.2, p(6.0)),
        inside(woofer.0, woofer.1, p(30.0))
    );
    // Classe : 1 enceinte et cerclages, 2 trous des haut-parleurs, 0 fond.
    let class = format!("if(gt({rims},0),1,if(gt({holes},0),2,if(gt({body},0),1,0)))");
    let lut = |c: [[u8; 3]; 3], k: usize| {
        format!(
            "'if(eq(val,2),{},if(eq(val,1),{},{}))'",
            c[2][k], c[1][k], c[0][k]
        )
    };
    let colors =
        |c: [[u8; 3]; 3]| format!("lutrgb=r={}:g={}:b={}", lut(c, 0), lut(c, 1), lut(c, 2));
    let (green, white) = ([25, 110, 45], [240, 240, 240]);
    let lit = colors([green, white, green]);
    let dark = colors([[18, 18, 18], [60, 60, 60], [18, 18, 18]]);
    let still = format!("format=yuv420p,loop=loop=-1:size=1,setpts=N/({fps}*TB)");
    let mut g = format!(
        "color=c=black:size={hw}x{h}:rate={fps},format=gray,trim=end_frame=1,geq=lum='{class}',\
         format=rgb24,split[c1][c2];\
         [c1]{dark},split[offl][offr];[offr]hflip,crop={rw}:{h}:0:0[offr2];\
         [offl][offr2]hstack,{still}[v0];\
         [c2]{lit},split[onl][onr];[onl]{still}[onl2];[onr]hflip,crop={rw}:{h}:0:0,{still}[onr2];\
         [v0][onl2]overlay=x=0:y=0:enable='{}'[v1];[v1][onr2]overlay=x={hw}:y=0:enable='{}'[v2];",
        on(&[0, 2]),
        on(&[1, 2])
    );
    // Ondes : trois arcs, chacun une petite image calculée une fois ; à chaque seconde ils
    // apparaissent l'un après l'autre, du plus proche au plus lointain.
    let t = p(14.0);
    let mut last = "v2".to_string();
    for (k, r) in [260.0, 320.0, 380.0].into_iter().enumerate() {
        let r = p(r);
        let (aw, ah) = (
            (0.2 * r + 2.0 * t) as i64 + 2,
            (1.2 * (r + t) + 2.0 * t) as i64 + 2,
        );
        let (lx, ly) = ((r + t) as i64 + 1, ah as f64 / 2.0);
        let (x0, y0) = (cx as i64 - lx, cy as i64 - ah / 2);
        let alpha = format!(
            "255*lte(abs(hypot(X-{lx},Y-{ly})-{r}),{t})*lt(X,{lx})*lt(abs(Y-{ly}),0.75*({lx}-X))"
        );
        let when =
            |sides: &[u32]| format!("({})*gte(mod(t,1),{})", on(sides), (k + 1) as f64 / 4.0);
        g += &format!(
            "color=c=black:size={aw}x{ah}:rate={fps},format=rgba,trim=end_frame=1,\
             geq=r={}:g={}:b={}:a='{alpha}',format=yuva420p,split[al{k}][ar{k}];\
             [ar{k}]hflip[ar{k}f];\
             [{last}][al{k}]overlay=eof_action=repeat:x={x0}:y={y0}:enable='{}'[w{k}];\
             [w{k}][ar{k}f]overlay=eof_action=repeat:x={}:y={y0}:enable='{}'[x{k}];",
            white[0],
            white[1],
            white[2],
            when(&[0, 2]),
            w - x0 - aw,
            when(&[1, 2])
        );
        last = format!("x{k}");
    }
    // Séparation au milieu, puis avancée : trois cases (gauche, droite, les deux), celle en
    // cours se remplit.
    let mut top = vec![rect(hw - px(2.0), 0, px(4.0), h, "0x5a5a5a")];
    let (cw, chh, cg) = (px(120.0), px(16.0), px(24.0));
    let cx0 = (w - (3 * cw + 2 * cg)) / 2;
    let cy0 = h - px(110.0);
    for k in 0..3 {
        let x = cx0 + k * (cw + cg);
        top.push(format!(
            "drawbox=x={x}:y={cy0}:w={cw}:h={chh}:c=0x404040:t=fill"
        ));
        let piece = cw / 8;
        for j in 0..8 {
            top.push(format!(
                "{}:enable='eq({step},{k})*gte(mod(t,{STEP}),{})'",
                rect(x + j * piece, cy0, piece, chh, "white"),
                j as f64 * STEP as f64 / 8.0
            ));
        }
    }
    let video = format!("{g}[{last}]{}", top.join(","));

    // Son : la voix et la musique (deux boucles embarquées, mono) passent ensemble dans aeval,
    // qui les envoie à gauche, à droite ou aux deux selon l'étape. La musique baisse pendant
    // l'annonce.
    let u = format!("mod(t,{cycle})");
    let left = format!("lt({u},{})+gte({u},{})", STEP, 2 * STEP);
    let right = format!("gte({u},{})", STEP);
    let duck = format!("(1-0.75*lt(mod(t,{STEP}),2))");
    let mix = format!("(0.8*val(0)+{duck}*val(1))");
    let source = |name: &str, bytes: &[u8]| match asset_path(name, bytes) {
        // asetpts : temps continus d'une boucle à l'autre (amovie repart de 0, ce qui figeait
        // l'image, mpv attendant que le son la rattrape).
        Some(p) => {
            format!("amovie=filename={p}:loop=0,asetpts=N/SR/TB,aresample=48000,pan=mono|c0=c0")
        }
        None => "anullsrc=r=48000:cl=mono".to_string(),
    };
    format!(
        "{video}[out0];{}[voix];{}[musique];\
         [voix][musique]amerge=inputs=2,aeval='({left})*{mix}|({right})*{mix}':c=stereo,\
         alimiter=limit=0.8[out1]",
        source("mire-voix-stereo.m4a", VOICE),
        source("mire-musique-stereo.m4a", MUSIC),
    )
}

/// Écrit `bytes` dans le cache de CueStar (ou le dossier temporaire) et renvoie le chemin sous la
/// forme admise par un graphe lavfi : entre apostrophes, deux-points échappés (« C\:/… »).
/// None si aucun dossier ne convient (chemin avec apostrophe, disque en lecture seule).
fn asset_path(name: &str, bytes: &[u8]) -> Option<String> {
    let candidates = [
        crate::project::APP.cache_file(name),
        Some(std::env::temp_dir().join(format!("cuestar-{name}"))),
    ];
    for path in candidates.into_iter().flatten() {
        let p = path.to_string_lossy().replace('\\', "/");
        if p.contains('\'') {
            continue;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let fresh = std::fs::read(&path).map(|b| b == bytes).unwrap_or(false);
        if fresh || std::fs::write(&path, bytes).is_ok() {
            return Some(format!("'{}'", p.replace(':', "\\:")));
        }
    }
    None
}

/// Musique de la mire stéréo, en une expression du temps `t` (mono), rendue une fois dans
/// `assets/mires/musique-stereo.m4a` par le test `regenerer_musique` : boucle de 32 s en quatre
/// parties de 8 s sur Do – La m – Fa – Sol (2 s par accord, 120 à la noire). Grosse caisse,
/// basse syncopée et charleston dès le début ; clap et accords piqués ensuite ; puis la
/// mélodie (question, puis réponse plus haute) ; roulement de caisse claire avant la reprise.
#[cfg(test)]
fn music() -> String {
    const LOOP: u32 = 32;
    let c = "mod(floor(t/2),4)";
    let root = format!("if(eq({c},0),0,if(eq({c},1),-3,if(eq({c},2),-7,-5)))");
    let third = format!("if(eq({c},1),3,4)");
    let part = format!("floor(mod(t,{LOOP})/8)");
    let from = |k: u32| format!("gte({part},{k})");
    let hz = |semi: &str, base: f64| format!("{base}*pow(2,({semi})/12)");
    let noise = "(2*random(0)-1)";
    let seq = |idx: &str, vals: &[i32]| {
        let mut e = vals[vals.len() - 1].to_string();
        for i in (0..vals.len() - 1).rev() {
            e = format!("if(eq({idx},{i}),{},{e})", vals[i]);
        }
        e
    };

    let tb = "mod(t,0.5)";
    let kick = format!("0.45*exp(-18*{tb})*sin(2*PI*(50*{tb}+2*(1-exp(-30*{tb}))))");
    let th = "mod(t,0.125)";
    let hats = format!("0.07*exp(-70*{th})*{noise}*(0.6+0.4*eq(mod(floor(t*8),2),1))");
    let to = "mod(t-0.25,0.5)";
    let ohat = format!("0.05*exp(-14*{to})*{noise}");
    let ts = "mod(t-0.5,1)";
    let clap = format!("0.18*{noise}*exp(-30*{ts})*(1+0.8*lt(mod({ts},0.012),0.006))");
    // Basse : croches syncopées, sauts d'octave ; autre motif dans la dernière partie.
    let i8 = "mod(floor(t*4),8)";
    let bass_a = seq(i8, &[0, 12, 0, 10, 7, 0, 12, 3]);
    let bass_b = seq(i8, &[0, 0, 12, 0, 10, 12, 7, 5]);
    let bn = format!("if(eq({part},3),{bass_b},{bass_a})");
    let bf = hz(&format!("{root}+{bn}"), 65.41);
    let t16 = "mod(t,0.25)";
    let bass =
        format!("0.24*min(1,{t16}*300)*exp(-5*{t16})*(sin(2*PI*{bf}*t)+0.3*sin(4*PI*{bf}*t))");
    // Accords piqués sur les contretemps.
    let stab_tones: Vec<String> = ["0", &third, "7"]
        .iter()
        .map(|iv| {
            let f = hz(&format!("{root}+{iv}+12"), 261.63);
            format!("(sin(2*PI*{f}*{to})+0.5*sin(4*PI*{f}*{to}))")
        })
        .collect();
    let stabs = format!(
        "0.08*min(1,{to}*400)*exp(-12*{to})*({})",
        stab_tones.join("+")
    );
    // Arpège rapide aigu (dernière partie).
    let t32 = "mod(t,0.125)";
    let tone = format!(
        "if(eq(mod(floor(t*8),4),0),0,if(eq(mod(floor(t*8),4),1),{third},if(eq(mod(floor(t*8),4),2),7,12)))"
    );
    let af = hz(&format!("{root}+{tone}+12"), 261.63);
    let arp = format!(
        "0.08*min(1,{t32}*300)*exp(-8*{t32})*(sin(2*PI*{af}*{t32})+0.4*sin(4*PI*{af}*{t32})*exp(-10*{t32}))"
    );
    // Mélodie : 32 doubles croches par partie (8 s), notes tenues jusqu'à la suivante.
    // Demi-tons au-dessus du do 5 ; R = silence, H = note précédente tenue.
    const R: i32 = 99;
    const H: i32 = -99;
    let question: [i32; 32] = [
        12, H, H, 9, H, 7, 9, H, 12, H, 9, H, 7, H, 4, H, //
        5, H, 7, 9, H, 12, H, 9, 7, H, H, H, 2, 4, 7, R,
    ];
    let answer: [i32; 32] = [
        16, H, 14, 12, H, 9, 12, H, 9, H, 7, H, 4, 7, 9, R, //
        9, H, 12, H, 14, H, 12, 9, 11, H, H, 7, 14, H, 12, R,
    ];
    let lead = |notes: &[i32; 32]| {
        // Note et âge (en doubles croches depuis l'attaque) pour chaque pas.
        let mut note = Vec::new();
        let mut age = Vec::new();
        let (mut cur, mut a) = (R, 0);
        for &n in notes {
            if n == H {
                a += 1;
            } else {
                cur = n;
                a = 0;
            }
            note.push(cur);
            age.push(a);
        }
        let i = "mod(floor(t*4),32)";
        let n = seq(i, &note);
        let tl = format!("(mod(t,0.25)+0.25*({}))", seq(i, &age));
        let f = hz(&n, 523.25);
        // Léger vibrato, attaque douce, décroissance lente.
        let ph = format!("2*PI*{f}*{tl}*(1+0.004*sin(2*PI*5.5*t))");
        format!(
            "0.11*lt({n},90)*min(1,{tl}*150)*exp(-1.6*{tl})*(sin({ph})+0.45*sin(2*{ph})+0.2*sin(3*{ph})+0.1*sin(4*{ph}))"
        )
    };
    let tr = "mod(t,0.125)";
    let roll = format!(
        "gte(mod(t,{LOOP}),{})*0.16*{noise}*exp(-30*{tr})*(0.4+0.6*(mod(t,{LOOP})-{}))",
        LOOP - 1,
        LOOP - 1
    );
    format!(
        "{kick}+{bass}+{hats}+{}*({clap}+{stabs})+eq({part},2)*{}+eq({part},3)*({}+{arp}+{ohat})+{roll}",
        from(1),
        lead(&question),
        lead(&answer)
    )
}

#[cfg(test)]
mod tests {
    /// Recalcule la boucle de musique de la mire stéréo après un changement de `music` :
    /// `cargo test -p cuestar --lib regenerer_musique -- --ignored` (ffmpeg requis).
    #[test]
    #[ignore]
    fn regenerer_musique() {
        let out = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/mires/musique-stereo.m4a"
        );
        let src = format!(
            "aevalsrc='{}':s=48000:c=mono:d=32,alimiter=limit=0.8",
            super::music().replace(',', "\\,")
        );
        let ok = std::process::Command::new("ffmpeg")
            .args([
                "-y", "-f", "lavfi", "-i", &src, "-c:a", "aac", "-b:a", "128k", out,
            ])
            .status()
            .expect("ffmpeg introuvable");
        assert!(ok.success());
    }
}
