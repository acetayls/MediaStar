/* OldStar : onglet Micros. Une carte par voie de micro HF (Sennheiser, Shure) : nom,
 * fréquence, pile, HF des deux antennes, niveau audio, mute et alertes. L'état arrive avec les
 * relevés des vu-mètres (champ « w »), quelques fois par seconde, tant que l'onglet est affiché.
 */
(function () {
    'use strict';

    var U = OS.u;
    var T = OS.t;
    var pane = null;
    var grid = null;
    var empty = null;
    var cards = {};     /* 'rx-ch' → éléments de la carte */
    var keys = '';      /* liste des cartes affichées, pour savoir quand reconstruire */
    var visible = false;
    var count = 0;      /* récepteurs dans les réglages */

    /* Courbes : l'historique vient du PC (GET /mics/history, un point par seconde, 30 min). */
    var hist = {};      /* 'rx-ch' → { t: [], b: [], a: [], c: [], f: [] } */
    var lastT = null;   /* dernier point reçu (secondes), pour ne demander que la suite */
    var nowS = 0;       /* heure du PC au dernier relevé (secondes) */
    var nowAt = 0;      /* heure locale (ms) de ce relevé */
    var span = 900;     /* fenêtre affichée (secondes) */
    var timer = null;
    var rangeBtns = [];
    var SPANS = [[300, '5 min'], [900, '15 min'], [1800, '30 min']];
    /* Pile, antenne A, antenne B, audio. */
    var TRACES = [['b', '#46c855', ['Pile', 'Battery']], ['a', '#4aa3ff', ['Antenne A', 'Antenna A']], ['c', '#f0a030', ['Antenne B', 'Antenna B']], ['f', '#e8e8ee', ['Audio', 'Audio']]];

    var WARN = {
        low_bat: ['Pile faible', 'Low battery'],
        low_rf: ['HF faible', 'Low RF'],
        rf_mute: ['Pas d’émetteur', 'No transmitter'],
        af_peak: ['Saturation', 'Audio peak'],
        rx_mute: ['Récepteur coupé', 'Receiver muted'],
        tx_mute: ['Émetteur coupé', 'Transmitter muted'],
        interference: ['Interférence', 'Interference'],
        encryption: ['Erreur de chiffrement', 'Encryption error']
    };
    /* Alertes qui passent la carte en rouge. */
    var SERIOUS = { low_bat: 1, low_rf: 1, interference: 1, encryption: 1 };

    /* Fond clair : les textes passent en sombre. */
    function isLight(hex) {
        var r = parseInt(hex.substr(1, 2), 16), g = parseInt(hex.substr(3, 2), 16), b = parseInt(hex.substr(5, 2), 16);
        return (r * 299 + g * 587 + b * 114) / 1000 > 140;
    }

    function freqText(khz) {
        if (!khz) { return ''; }
        var mhz = Math.floor(khz / 1000), rest = String(khz % 1000);
        while (rest.length < 3) { rest = '0' + rest; }
        return mhz + '.' + rest + ' MHz';
    }

    function batText(m) {
        if (m.mins !== null && m.mins !== undefined) {
            var h = Math.floor(m.mins / 60), mn = m.mins % 60;
            return h + ' h ' + (mn < 10 ? '0' : '') + mn;
        }
        if (m.bat !== null && m.bat !== undefined) { return m.bat + ' %'; }
        return '–';
    }

    function vbar(label) {
        var box = U.el('div', 'mic-rf');
        var track = U.el('div', 'mic-rf-track');
        var fill = U.el('div', 'mic-rf-fill');
        track.appendChild(fill);
        box.appendChild(track);
        var lab = U.el('div', 'mic-rf-label', label);
        box.appendChild(lab);
        return { box: box, fill: fill, label: lab };
    }

    function build(m) {
        var c = U.el('div', 'mic');
        var head = U.el('div', 'mic-head');
        var dot = U.el('div', 'dot');
        var name = U.el('div', 'mic-name', '');
        var freq = U.el('div', 'mic-freq', '');
        head.appendChild(dot);
        head.appendChild(name);
        head.appendChild(freq);
        c.appendChild(head);
        var sub = U.el('div', 'mic-sub', '');
        c.appendChild(sub);

        var body = U.el('div', 'mic-body');
        /* Pile : 5 segments et le temps ou le pourcentage. */
        var bat = U.el('div', 'mic-bat');
        var cells = U.el('div', 'mic-bat-cells');
        var segs = [], i;
        for (i = 0; i < 5; i++) {
            segs.push(U.el('div', 'mic-seg'));
            cells.appendChild(segs[i]);
        }
        bat.appendChild(cells);
        var batTxt = U.el('div', 'mic-bat-text', '–');
        bat.appendChild(batTxt);
        body.appendChild(bat);
        /* HF des antennes A et B. */
        var a = vbar('A'), b = vbar('B');
        body.appendChild(a.box);
        body.appendChild(b.box);
        /* Audio : niveau et crête. */
        var af = U.el('div', 'mic-af');
        var afTrack = U.el('div', 'mic-af-track');
        var afFill = U.el('div', 'mic-af-fill');
        var afPeak = U.el('div', 'mic-af-peak');
        afTrack.appendChild(afFill);
        afTrack.appendChild(afPeak);
        af.appendChild(afTrack);
        af.appendChild(U.el('div', 'mic-af-label', 'AF'));
        body.appendChild(af);
        c.appendChild(body);

        var foot = U.el('div', 'mic-foot');
        var mute = U.el('div', 'mic-mute', 'MUTE');
        var warn = U.el('div', 'mic-warn', '');
        foot.appendChild(mute);
        foot.appendChild(warn);
        c.appendChild(foot);

        /* Courbes des quatre grandeurs sur la fenêtre choisie. */
        var tl = U.el('div', 'mic-tl');
        var canvas = document.createElement('canvas');
        canvas.height = 90;
        tl.appendChild(canvas);
        var legend = U.el('div', 'mic-tl-legend');
        U.each(TRACES, function (tr) {
            var item = U.el('span', 'mic-tl-item', T(tr[2][0], tr[2][1]));
            item.style.color = tr[1];
            legend.appendChild(item);
        });
        tl.appendChild(legend);
        c.appendChild(tl);
        return { canvas: canvas, root: c, dot: dot, name: name, freq: freq, sub: sub, segs: segs, batTxt: batTxt, a: a, b: b, afFill: afFill, afPeak: afPeak, mute: mute, warn: warn, last: '' };
    }

    function update(e, m) {
        /* Rien n'a changé depuis le dernier relevé : on ne touche pas au DOM (vieux iPad). */
        var sig = JSON.stringify(m);
        if (sig === e.last) { return; }
        e.last = sig;
        U.text(e.name, m.name || ('#' + (m.rx + 1)));
        U.text(e.freq, freqText(m.freq));
        U.text(e.sub, m.brand + (m.model ? ' ' + m.model : '') + (m.ch > 0 && m.brand === 'Shure' ? ' · ' + T('voie', 'ch') + ' ' + m.ch : ''));
        var bars = m.bars === null || m.bars === undefined ? -1 : m.bars, i;
        for (i = 0; i < 5; i++) {
            e.segs[i].className = 'mic-seg' + (i < bars ? (bars <= 1 ? ' low' : ' on') : '');
        }
        U.text(e.batTxt, m.tx ? batText(m) : '–');
        e.a.fill.style.height = m.rf_a + '%';
        e.b.fill.style.height = m.rf_b + '%';
        U.setClass(e.a.label, 'act', m.ant === 1);
        U.setClass(e.b.label, 'act', m.ant === 2);
        U.text(e.a.label, 'A' + (m.dbm_a !== null && m.dbm_a !== undefined ? ' ' + m.dbm_a : ''));
        U.text(e.b.label, 'B' + (m.dbm_b !== null && m.dbm_b !== undefined ? ' ' + m.dbm_b : ''));
        e.afFill.style.width = m.af + '%';
        e.afPeak.style.left = Math.min(m.peak, 99) + '%';
        U.setClass(e.afFill, 'hot', m.af >= 90);
        e.mute.style.display = m.mute ? 'block' : 'none';

        var texts = [], serious = false;
        if (!m.online) {
            texts.push(T('Récepteur hors ligne', 'Receiver offline'));
            serious = true;
        } else if (!m.tx) {
            texts.push(T('Pas d’émetteur', 'No transmitter'));
        }
        U.each(m.warn || [], function (w) {
            if ((w === 'rf_mute' || w === 'low_rf') && !m.tx) { return; }
            if (WARN[w]) { texts.push(T(WARN[w][0], WARN[w][1])); }
            if (SERIOUS[w] && m.tx) { serious = true; }
        });
        U.text(e.warn, texts.join(' · '));
        e.dot.className = 'dot' + (m.online && m.tx ? ' ok' : (m.online ? ' idle' : ' bad'));
        /* Couleur choisie pour la voie ; une alerte grave repasse la carte en rouge. */
        var bg = !serious && /^#[0-9a-f]{6}$/i.test(m.bg || '') ? m.bg : '';
        e.root.style.background = bg;
        e.root.className = 'mic' + (serious ? ' alert' : '') + (m.online && !m.tx ? ' notx' : '') + (bg && isLight(bg) ? ' light' : '');
    }


    function ageOf() { return nowS + (U.now() - nowAt) / 1000; }

    /* Une courbe par grandeur ; la ligne est coupée quand le récepteur a été hors ligne. */
    function draw(key, canvas) {
        var w = canvas.clientWidth, h = canvas.height;
        if (!w) { return; }
        if (canvas.width !== w) { canvas.width = w; }
        var g = canvas.getContext('2d');
        g.fillStyle = '#1a1a1f';
        g.fillRect(0, 0, w, h);
        g.strokeStyle = '#33333b';
        g.lineWidth = 1;
        var i, y;
        for (i = 1; i < 4; i++) {
            y = Math.round(h * i / 4) + 0.5;
            g.beginPath();
            g.moveTo(0, y);
            g.lineTo(w, y);
            g.stroke();
        }
        var d = hist[key];
        if (!d || !d.t.length) { return; }
        var now = ageOf(), t0 = now - span, x, j, k, v, pen, prevT;
        g.lineWidth = 2;
        for (k = 0; k < TRACES.length; k++) {
            g.strokeStyle = TRACES[k][1];
            g.beginPath();
            pen = false;
            prevT = -1000;
            for (j = 0; j < d.t.length; j++) {
                if (d.t[j] < t0) { continue; }
                v = d[TRACES[k][0]][j];
                if (v < 0) { pen = false; continue; }
                x = (d.t[j] - t0) / span * w;
                y = h - 2 - U.clamp(v, 0, 100) / 100 * (h - 4);
                if (!pen || d.t[j] - prevT > 5) { g.moveTo(x, y); } else { g.lineTo(x, y); }
                pen = true;
                prevT = d.t[j];
            }
            g.stroke();
        }
    }

    function drawAll() {
        var key;
        for (key in cards) {
            if (cards.hasOwnProperty(key)) { draw(key, cards[key].canvas); }
        }
    }

    function merge(d) {
        if (d.now < nowS) { hist = {}; lastT = null; }   /* OldStar a redémarré */
        nowS = d.now;
        nowAt = U.now();
        U.each(d.series || [], function (sr) {
            var h = hist[sr.k], i, cut;
            if (!h) { h = hist[sr.k] = { t: [], b: [], a: [], c: [], f: [] }; }
            for (i = 0; i < sr.t.length; i++) {
                h.t.push(sr.t[i]);
                h.b.push(sr.b[i]);
                h.a.push(sr.a[i]);
                h.c.push(sr.c[i]);
                h.f.push(sr.f[i]);
                if (lastT === null || sr.t[i] > lastT) { lastT = sr.t[i]; }
            }
            /* On ne garde que 30 minutes. */
            cut = 0;
            while (cut < h.t.length && h.t[cut] < d.now - 1800) { cut++; }
            if (cut > 0) {
                h.t.splice(0, cut); h.b.splice(0, cut); h.a.splice(0, cut); h.c.splice(0, cut); h.f.splice(0, cut);
            }
        });
    }

    function fetchHistory() {
        OS.transport.get('/mics/history' + (lastT === null ? '' : '?since=' + lastT), function (d) {
            if (d && visible) {
                merge(d);
                drawAll();
            }
        });
    }

    function setSpan(sec) {
        span = sec;
        var i;
        for (i = 0; i < rangeBtns.length; i++) { U.setClass(rangeBtns[i].el, 'on', rangeBtns[i].sec === sec); }
        drawAll();
    }

    var frames = {};    /* rx → { dot, title, host } : l'en-tête du cadre d'un récepteur */

    /* Cadre d'un récepteur : en-tête (marque, modèle, adresse, état), puis ses voies. */
    function buildFrame() {
        var root = U.el('div', 'mic-frame');
        var head = U.el('div', 'mic-frame-head');
        var dot = U.el('div', 'dot');
        var title = U.el('div', 'mic-frame-title', '');
        var host = U.el('div', 'mic-frame-host', '');
        head.appendChild(dot);
        head.appendChild(title);
        head.appendChild(host);
        root.appendChild(head);
        var body = U.el('div', 'mic-frame-body');
        root.appendChild(body);
        return { root: root, body: body, dot: dot, title: title, host: host };
    }

    function updateFrames(list) {
        var by = {}, i, m;
        for (i = 0; i < list.length; i++) {
            m = list[i];
            (by[m.rx] = by[m.rx] || []).push(m);
        }
        var rx;
        for (rx in by) {
            if (!by.hasOwnProperty(rx) || !frames[rx]) { continue; }
            var group = by[rx], online = 0;
            for (i = 0; i < group.length; i++) { if (group[i].online) { online++; } }
            var f = frames[rx];
            f.dot.className = 'dot' + (online === group.length ? ' ok' : (online ? ' idle' : ' bad'));
            U.text(f.title, group[0].brand + (group[0].model ? ' ' + group[0].model : ''));
            U.text(f.host, group[0].host || '');
        }
    }

    function onMics(list) {
        var k = [], i;
        for (i = 0; i < list.length; i++) { k.push(list[i].rx + '-' + list[i].ch); }
        var joined = k.join(',');
        if (joined !== keys) {
            keys = joined;
            cards = {};
            frames = {};
            U.empty(grid);
            for (i = 0; i < list.length; i++) {
                var rx = list[i].rx;
                if (!frames[rx]) {
                    frames[rx] = buildFrame();
                    grid.appendChild(frames[rx].root);
                }
                cards[k[i]] = build(list[i]);
                frames[rx].body.appendChild(cards[k[i]].root);
            }
        }
        empty.style.display = list.length ? 'none' : 'block';
        for (i = 0; i < list.length; i++) { update(cards[k[i]], list[i]); }
        updateFrames(list);
        drawAll();
    }

    OS.tabs = OS.tabs || [];
    OS.tabs.push({
        id: 'micros',
        label: T('Micros', 'Mics'),
        visible: function (snap) { return (snap.wireless || 0) > 0; },
        init: function (p) {
            pane = p;
            U.setClass(pane, 'micros', true);
            var bar = U.el('div', 'mic-range');
            bar.appendChild(U.el('span', 'mic-range-label', T('Courbes :', 'Timeline:')));
            U.each(SPANS, function (sp) {
                var b = U.el('button', 'mic-range-btn' + (sp[0] === span ? ' on' : ''), sp[1]);
                b.type = 'button';
                U.tap(b, function () { setSpan(sp[0]); });
                bar.appendChild(b);
                rangeBtns.push({ el: b, sec: sp[0] });
            });
            pane.appendChild(bar);
            grid = U.el('div', 'mic-grid');
            empty = U.el('div', 'empty', T('Recherche des récepteurs…', 'Looking for receivers…'));
            pane.appendChild(empty);
            pane.appendChild(grid);
        },
        build: function (snap) {
            count = snap.wireless || 0;
            U.text(empty, count ? T('Recherche des récepteurs…', 'Looking for receivers…') : T('Aucun récepteur dans les réglages d’OldStar.', 'No receiver in OldStar settings.'));
        },
        show: function (on) {
            visible = on;
            OS.transport.wantMeters(on, 'micros');
            if (timer) { window.clearInterval(timer); timer = null; }
            if (on) {
                fetchHistory();
                timer = window.setInterval(fetchHistory, 2000);
            }
        },
        meters: function (d) {
            if (!visible || !d.w) { return; }
            onMics(d.w);
        }
    });
}());
