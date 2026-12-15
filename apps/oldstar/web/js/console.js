/* OldStar : onglet Console (Yamaha CL/QL). Tranches des voies d'entrée ou des mix : nom,
 * vu-mètre, fader, ON ; détail d'une voie : EQ paramétrique 4 bandes et envois vers les mix.
 */
(function () {
    'use strict';

    var U = OS.u;
    var IN = 'MIXER:Current/InCh';
    var MIX = 'MIXER:Current/Mix';
    var ST = 'MIXER:Current/St';
    var MUTE = 'MIXER:Current/MuteGrpCtrl';
    var DCA = 'MIXER:Current/DCA';
    /* Couleurs de voie des CL/QL (Label/Color) : texte renvoyé par la console. */
    var COLORS = { Red: '#d9534f', Orange: '#e8923a', Yellow: '#d8c43a', Green: '#4cae5a', Blue: '#4a86d8', Purple: '#9b6bd3', White: '#d8d8dc' };

    var pane = null, head = null, info = null, strips = null, masterBox = null, detail = null;
    var cfg = null;          /* snap.yamaha */
    var view = 'in';         /* 'in' ou 'mix' */
    var meterEls = { i: [], m: [], s: null };
    var meterVals = { i: [], m: [] };
    var visible = false;
    var viewButtons = {};
    var sof = -1;            /* Sends on Fader : mix choisi, -1 : arrêt */
    var sofBtn = null, sofBar = null, sofPick = null, muteBar = null;

    function statusText() {
        if (!cfg) { return ''; }
        if (!cfg.enabled) { return OS.t('Console désactivée dans les réglages', 'Console disabled in settings'); }
        if (cfg.connected) { return OS.t('Console connectée', 'Console connected') + (cfg.model ? ' : ' + cfg.model : ''); }
        return OS.t('Console hors ligne', 'Console offline') + (cfg.error ? ' (' + cfg.error + ')' : '');
    }

    function drawStatus() {
        U.text(info, statusText());
        info.className = 'info ' + (cfg && cfg.connected ? 'ok' : 'bad');
    }

    /* Bouton ON lié à un paramètre 0/1. */
    function onButton(addr, x, y, label, group) {
        var b = U.el('div', 'btn on-btn', label || 'ON');
        var cur = 0;
        OS.watch(addr, x, y, function (v) {
            cur = v ? 1 : 0;
            U.setClass(b, 'lit', cur === 1);
        }, group);
        U.tap(b, function () { OS.setParam(addr, x, y, cur ? 0 : 1); });
        return b;
    }

    /* Graduation d'un fader de console : 10, 5, 0 (repère), 5, 10, 20, 30, 40, 50, 60 et ∞ (dB,
     * les négatifs sans signe). Les repères suivent la courbe du fader : ils sont aux positions où
     * le curseur donne ces niveaux. */
    var MARKS = [[10, '10'], [5, '5'], [0, '0'], [-5, '5'], [-10, '10'], [-20, '20'], [-30, '30'], [-40, '40'], [-50, '50'], [-60, '60'], [null, '∞']];
    var MINORS = [7.5, 2.5, -2.5, -7.5, -15, -25, -35, -45, -55];

    function scale() {
        var box = U.el('div', 'sl-scale');
        function mark(db, label) {
            var pos = db === null ? 0 : U.rawToPos(Math.round(db * 100));
            var m = U.el('div', 'sl-mark' + (db === 0 ? ' zero' : '') + (label ? '' : ' minor'));
            m.style.bottom = (pos * 100).toFixed(2) + '%';
            if (label) { m.appendChild(U.el('span', 'sl-mark-n', label)); }
            m.appendChild(U.el('span', 'sl-mark-t'));
            box.appendChild(m);
        }
        U.each(MINORS, function (db) { mark(db, ''); });
        U.each(MARKS, function (mk) { mark(mk[0], mk[1]); });
        return box;
    }

    /* Fader lié à un niveau (centièmes de dB). */
    function fader(addr, x, y, vertical, group) {
        var val = U.el('div', 'db', '–');
        var send = U.throttle(function (raw) { OS.setParam(addr, x, y, raw); }, 50);
        var s = U.slider({
            vertical: vertical,
            onChange: function (n) {
                var raw = U.posToRaw(n);
                U.text(val, U.rawToDb(raw));
                send(raw);
            }
        });
        if (vertical) { s.el.appendChild(scale()); }
        OS.watch(addr, x, y, function (v) {
            if (s.dragging()) { return; }
            s.set(U.rawToPos(v));
            U.text(val, U.rawToDb(v));
        }, group);
        return { slider: s, value: val };
    }

    function strip(base, ch, isInput) {
        var master = base === ST;
        var dca = base === DCA;
        var st = U.el('div', 'strip' + (master ? ' master' : ''));
        var dflt = master ? 'ST' : dca ? 'DCA ' + (ch + 1) : (isInput ? 'CH ' : 'MIX ') + (ch + 1);
        var name = U.el('div', 'name', dflt);
        OS.watch(base + '/Label/Name', ch, 0, function (v) {
            U.text(name, v || dflt);
        }, 'strips');
        /* CL/QL : le nom prend la couleur de la voie, comme sur la console. */
        if (cfg.extras && !master) {
            OS.watch(base + '/Label/Color', ch, 0, function (v) {
                var c = COLORS[v];
                name.style.background = c || '';
                name.style.color = c ? '#101014' : '';
            }, 'strips');
        }
        st.appendChild(U.el('div', 'num', master ? 'ST' : String(ch + 1)));
        st.appendChild(name);

        var body = U.el('div', 'strip-body');
        var meter = U.el('div', 'meter');
        /* Zones de couleur fixes (vert, orange, rouge en haut) ; `fill` est le cache qui recouvre
         * la partie au-dessus du niveau. */
        var fill = U.el('div', 'meter-fill');
        meter.appendChild(fill);
        var withMeter = cfg.meters && !dca && (!master || cfg.st_meter);
        if (withMeter) { body.appendChild(meter); }
        /* Sends on Fader : le fader et le ON pilotent l'envoi de la voie vers le mix choisi. */
        var useSend = isInput && sof >= 0;
        var f = useSend ? fader(IN + '/ToMix/Level', ch, sof, true, 'strips') : fader(base + '/Fader/Level', ch, 0, true, 'strips');
        body.appendChild(f.slider.el);
        st.appendChild(body);
        st.appendChild(f.value);
        st.appendChild(useSend ? onButton(IN + '/ToMix/On', ch, sof, 'ON', 'strips') : onButton(base + '/Fader/On', ch, 0, 'ON', 'strips'));
        if (useSend) { U.setClass(st, 'sof', true); }
        if (isInput) {
            var sel = U.el('div', 'btn sel-btn', cfg.eq === false ? OS.t('Envois', 'Sends') : OS.t('EQ / Envois', 'EQ / Sends'));
            U.tap(sel, function () { openDetail(ch); });
            st.appendChild(sel);
        }
        if (master) {
            if (withMeter) { meterEls.s = fill; }
        } else if (!dca) {
            (isInput ? meterEls.i : meterEls.m)[ch] = fill;
        }
        return st;
    }

    function buildStrips() {
        OS.unwatch('strips');
        U.empty(strips);
        U.empty(masterBox);
        meterEls = { i: [], m: [], s: null };
        meterVals = { i: [], m: [], s: -1 };
        if (!cfg || !cfg.enabled) { return; }
        var row = U.el('div', 'strip-row');
        var n = view === 'in' ? cfg.channels : view === 'dca' ? cfg.dcas : cfg.mixes, i;
        for (i = 0; i < n; i++) {
            row.appendChild(strip(view === 'in' ? IN : view === 'dca' ? DCA : MIX, i, view === 'in'));
        }
        /* DM3 : fader général (stéréo) toujours visible à droite, hors de la zone qui défile ;
           pas en Sends on Fader. */
        var hasMaster = !!(cfg.master && sof < 0);
        if (hasMaster) { masterBox.appendChild(strip(ST, 0, false)); }
        masterBox.style.display = hasMaster ? 'block' : 'none';
        strips.style.right = hasMaster ? '92px' : '0';
        strips.appendChild(row);
        buildMute();
        U.setClass(viewButtons['in'], 'on', view === 'in');
        U.setClass(viewButtons.mix, 'on', view === 'mix');
        if (viewButtons.dca) {
            viewButtons.dca.style.display = cfg.dcas > 0 ? '' : 'none';
            U.setClass(viewButtons.dca, 'on', view === 'dca');
        }
        drawSof();
    }

    /* Groupes de mute (DM3) : un bouton par groupe, allumé quand le groupe est actif. */
    function buildMute() {
        if (!muteBar) { return; }
        U.empty(muteBar);
        var n = cfg && cfg.mute_groups ? cfg.mute_groups : 0, i;
        muteBar.style.display = n > 0 ? 'block' : 'none';
        if (n > 0) { muteBar.appendChild(U.el('span', 'mute-title', 'MUTE')); }
        var maddr = cfg && cfg.mute_addr ? cfg.mute_addr : MUTE;
        for (i = 0; i < n; i++) {
            (function (g) {
                var def = 'GRP ' + (g + 1);
                var b = onButton(maddr + '/On', g, 0, def, 'strips');
                U.setClass(b, 'mute-btn', true);
                OS.watch(maddr + '/Label/Name', g, 0, function (v) { U.text(b, v ? v : def); }, 'strips');
                muteBar.appendChild(b);
            }(i));
        }
        layoutStrips();
    }

    /* ---------- Sends on Fader ---------- */

    function mixName(m) {
        var p = OS.param(MIX + '/Label/Name', m, 0);
        return p && p.v ? p.v : 'MIX ' + (m + 1);
    }

    function drawSof() {
        if (!sofBar) { return; }
        U.setClass(sofBtn, 'lit', sof >= 0);
        sofBar.style.display = sof >= 0 ? 'block' : 'none';
        if (sof >= 0) {
            var n = mixName(sof), d = 'MIX ' + (sof + 1);
            U.text(sofBar.firstChild, 'SENDS ON FADER → ' + (n === d ? d : n + ' (' + d + ')'));
        }
        layoutStrips();
    }

    function setSof(m) {
        sof = m;
        sofPick.style.display = 'none';
        if (m >= 0) {
            view = 'in';
            OS.transport.send({ c: 'loadsends', mix: m });
        }
        buildStrips();
    }

    function openSofPick() {
        if (sof >= 0) { setSof(-1); return; }
        U.empty(sofPick);
        sofPick.appendChild(U.el('div', 'list-title', OS.t('Envois vers quel mix ?', 'Sends to which mix?')));
        var i;
        for (i = 0; i < cfg.mixes; i++) {
            (function (m) {
                var b = U.el('div', 'btn seg', mixName(m));
                U.tap(b, function () { setSof(m); });
                sofPick.appendChild(b);
            }(i));
        }
        var c = U.el('div', 'btn seg', OS.t('Annuler', 'Cancel'));
        U.tap(c, function () { sofPick.style.display = 'none'; layoutStrips(); });
        sofPick.appendChild(c);
        sofPick.style.display = 'block';
        layoutStrips();
    }

    /* Les tranches commencent sous la barre (et le bandeau Sends on Fader s'il est affiché). */
    function layoutStrips() {
        if (!strips || !head) { return; }
        var top = head.offsetHeight + (muteBar && muteBar.style.display !== 'none' ? muteBar.offsetHeight : 0) + (sofBar.style.display === 'none' ? 0 : sofBar.offsetHeight) +
            (sofPick.style.display === 'none' ? 0 : sofPick.offsetHeight);
        var mh = head.offsetHeight + (muteBar && muteBar.style.display !== 'none' ? muteBar.offsetHeight : 0);
        sofBar.style.top = mh + 'px';
        sofPick.style.top = mh + 'px';
        strips.style.top = top + 'px';
        masterBox.style.top = top + 'px';
    }

    /* ---------- Détail d'une voie ---------- */

    /* Réglage horizontal lié à un paramètre entier entre lo et hi. */
    function paramRow(label, addr, ch, lo, hi, fmt, g) {
        var row = U.el('div', 'param');
        row.appendChild(label);
        var val = U.el('div', 'param-value', '–');
        var send = U.throttle(function (raw) { OS.setParam(addr, ch, 0, raw); }, 50);
        var s = U.slider({
            vertical: false,
            onChange: function (n) {
                var raw = Math.round(lo + n * (hi - lo));
                U.text(val, fmt(raw));
                send(raw);
            }
        });
        OS.watch(addr, ch, 0, function (v) {
            if (s.dragging()) { return; }
            s.set((v - lo) / (hi - lo));
            U.text(val, fmt(v));
        }, g);
        row.appendChild(s.el);
        row.appendChild(val);
        return row;
    }

    function dbTenth(raw) { return (raw / 10).toFixed(1) + ' dB'; }

    function channelSection(ch, g) {
        var sec = U.el('div', 'section');
        var head = U.el('div', 'section-head');
        head.appendChild(U.el('div', 'section-title', OS.t('Voie', 'Channel')));
        sec.appendChild(head);
        sec.appendChild(paramRow(U.el('div', 'param-label', OS.t('Gain', 'Gain')), IN + '/Port/HA/Gain', ch, -600, 6600,
            function (raw) { return (raw / 100).toFixed(1) + ' dB'; }, g));
        sec.appendChild(paramRow(U.el('div', 'param-label', 'Pan'), IN + '/ToSt/Pan', ch, -63, 63,
            function (raw) { return raw === 0 ? 'C' : raw < 0 ? 'L' + (-raw) : 'R' + raw; }, g));
        [['Dyna1', 'Gate', -720], ['Dyna2', OS.t('Comp', 'Comp'), -540]].forEach(function (d) {
            var lab = U.el('div', 'param-label', d[1]);
            OS.watch(IN + '/' + d[0] + '/Type', ch, 0, function (v) { U.text(lab, v ? String(v) : d[1]); }, g);
            sec.appendChild(paramRow(lab, IN + '/' + d[0] + '/Threshold', ch, d[2], 0, dbTenth, g));
        });
        return sec;
    }

    function openDetail(ch) {
        closeDetail();
        OS.transport.send({ c: 'load', ch: ch });
        var g = 'detail';
        var box = U.el('div', 'detail-box');
        var top = U.el('div', 'detail-head');
        var title = U.el('div', 'detail-title', 'CH ' + (ch + 1));
        OS.watch(IN + '/Label/Name', ch, 0, function (v) {
            U.text(title, 'CH ' + (ch + 1) + (v ? ' : ' + v : ''));
        }, g);
        var close = U.el('div', 'btn close-btn', OS.t('Fermer', 'Close'));
        U.tap(close, closeDetail);
        top.appendChild(title);
        if (cfg.extras) { top.appendChild(onButton('MIXER:Current/Cue/InCh/On', ch, 0, 'CUE', g)); }
        top.appendChild(close);
        box.appendChild(top);

        var body = U.el('div', 'detail-body scroll');

        /* CL/QL : préampli, pan et seuils de dynamique (protocole de base). */
        if (cfg.extras) { body.appendChild(channelSection(ch, g)); }

        /* EQ façon CL/QL (eq.js). Absent sur la DM3 et la QL1 : elles ne l'exposent pas par le réseau. */
        if (cfg.eq !== false) {
            var eq = U.el('div', 'section');
            body.appendChild(eq);
            OS.eq.build(eq, ch, cfg, g);
        } else {
            body.appendChild(U.el('div', 'note', OS.t(
                cfg.dm3 ? 'EQ et vu-mètres : la DM3 ne les donne pas par le réseau (réglez-les sur la console).' : 'EQ : cette console ne le donne pas par le réseau (réglez-le sur la console).',
                cfg.dm3 ? 'EQ and meters: the DM3 does not provide them over the network (set them on the console).' : 'EQ: this console does not provide it over the network (set it on the console).'
            )));
        }

        /* Envois */
        var sends = U.el('div', 'section');
        var sh = U.el('div', 'section-head');
        sh.appendChild(U.el('div', 'section-title', OS.t('Envois vers les mix', 'Sends to mixes')));
        sends.appendChild(sh);
        var m;
        for (m = 0; m < cfg.mixes; m++) {
            var row = U.el('div', 'param');
            var lab = U.el('div', 'param-label', 'MIX ' + (m + 1));
            (function (lab, m) {
                OS.watch(MIX + '/Label/Name', m, 0, function (v) { U.text(lab, v || ('MIX ' + (m + 1))); }, g);
            }(lab, m));
            row.appendChild(lab);
            var f = fader(IN + '/ToMix/Level', ch, m, false, g);
            row.appendChild(f.slider.el);
            row.appendChild(f.value);
            U.setClass(f.value, 'param-value', true);
            row.appendChild(onButton(IN + '/ToMix/On', ch, m, 'ON', g));
            sends.appendChild(row);
        }
        body.appendChild(sends);
        box.appendChild(body);
        detail.appendChild(box);
        detail.style.display = 'block';
    }

    function closeDetail() {
        OS.unwatch('detail');
        U.empty(detail);
        detail.style.display = 'none';
    }

    /* ---------- Onglet ---------- */

    function viewButton(id, label) {
        var b = U.el('div', 'btn seg', label);
        U.tap(b, function () {
            if (view === id) { return; }
            view = id;
            if (id !== 'in') { sof = -1; }
            buildStrips();
        });
        viewButtons[id] = b;
        return b;
    }

    OS.tabs = OS.tabs || [];
    OS.tabs.push({
        id: 'console',
        label: 'Console',
        visible: function (snap) { return !(snap.yamaha && snap.yamaha.kind === 'none'); },
        init: function (p) {
            pane = p;
            U.setClass(pane, 'console', true);
            head = U.el('div', 'bar');
            info = U.el('div', 'info', '');
            var seg = U.el('div', 'segs');
            seg.appendChild(viewButton('in', OS.t('Entrées', 'Inputs')));
            seg.appendChild(viewButton('mix', 'Mix'));
            seg.appendChild(viewButton('dca', 'DCA'));
            sofBtn = U.el('div', 'btn seg sof-btn', 'SENDS ON FADER');
            U.tap(sofBtn, openSofPick);
            seg.appendChild(sofBtn);
            head.appendChild(info);
            head.appendChild(seg);
            pane.appendChild(head);
            muteBar = U.el('div', 'mute-bar');
            muteBar.style.display = 'none';
            pane.appendChild(muteBar);
            sofBar = U.el('div', 'sof-bar');
            sofBar.appendChild(U.el('div', 'sof-text', ''));
            var back = U.el('div', 'btn sof-back', OS.t('◀ Retour aux faders', '◀ Back to faders'));
            U.tap(back, function () { setSof(-1); });
            sofBar.appendChild(back);
            sofBar.style.display = 'none';
            pane.appendChild(sofBar);
            sofPick = U.el('div', 'sof-pick');
            sofPick.style.display = 'none';
            pane.appendChild(sofPick);
            window.addEventListener('resize', layoutStrips, false);
            strips = U.el('div', 'strips scroll');
            pane.appendChild(strips);
            masterBox = U.el('div', 'strip-master');
            pane.appendChild(masterBox);
            detail = U.el('div', 'detail');
            detail.style.display = 'none';
            pane.appendChild(detail);
        },
        build: function (snap) {
            cfg = snap.yamaha || null;
            sof = -1;
            closeDetail();
            drawStatus();
            buildStrips();
            OS.transport.wantMeters(visible && cfg && cfg.meters);
        },
        show: function (on) {
            visible = on;
            if (on) { window.setTimeout(layoutStrips, 0); }
            OS.transport.wantMeters(on && cfg && cfg.meters);
        },
        ev: function (e) {
            if (e.e === 'ys' && cfg) {
                cfg.connected = e.connected;
                cfg.model = e.model;
                cfg.error = e.error;
                drawStatus();
            }
        },
        meters: function (d) {
            if (!visible) { return; }
            var list = view === 'in' ? d.i : d.m;
            var els = view === 'in' ? meterEls.i : meterEls.m;
            var old = view === 'in' ? meterVals.i : meterVals.m;
            var i, v;
            if (meterEls.s && typeof d.s === 'number' && meterVals.s !== d.s) {
                meterVals.s = d.s;
                meterEls.s.style.height = (100 - d.s) + '%';
            }
            if (!list) { return; }
            for (i = 0; i < els.length && i < list.length; i++) {
                v = list[i];
                if (old[i] !== v && els[i]) {
                    old[i] = v;
                    els[i].style.height = (100 - v) + '%';
                }
            }
        }
    });
}());
