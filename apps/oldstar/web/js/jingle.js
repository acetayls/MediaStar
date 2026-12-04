/* OldStar : onglet JingleStar. Un bloc par module actif de JingleStar : un pad de jingles
 * (un bouton par jingle, couleur et nom du projet, avancement quand il joue), les commandes de
 * la playlist, ou celles d'une conduite GO. L'état vient du PC (GET /jingle, lu environ deux fois
 * par seconde tant que l'onglet est affiché) ; les ordres repartent en {"c":"js",…}.
 */
(function () {
    'use strict';

    var U = OS.u;
    var T = OS.t;
    var pane = null;
    var root = null;        /* contenu reconstruit quand la structure change */
    var visible = false;
    var timer = null;
    var sig = '';           /* structure affichée, pour savoir quand reconstruire */
    var mods = {};          /* numéro de module → éléments à mettre à jour */
    var failures = 0;

    function send(m, a, v) {
        var msg = { c: 'js', m: m, a: a };
        if (v !== undefined) { msg.v = v; }
        OS.transport.send(msg);
    }

    function flash(el) {
        U.setClass(el, 'flash', true);
        window.setTimeout(function () { U.setClass(el, 'flash', false); }, 180);
    }

    /* Symboles de transport : les mêmes formes que dans JingleStar (carré de 14 unités). */
    var ICONS = {
        play: '<polygon points="2.1,0 13.3,7 2.1,14"/>',
        pause: '<rect x="1.75" y="1.05" width="4.2" height="11.9" rx="1"/><rect x="8.05" y="1.05" width="4.2" height="11.9" rx="1"/>',
        stop: '<rect x="1.4" y="1.4" width="11.2" height="11.2" rx="1"/>',
        prev: '<rect x="0" y="1.4" width="2.45" height="11.2"/><polygon points="12.6,1.4 12.6,12.6 3.5,7"/>',
        next: '<rect x="11.55" y="1.4" width="2.45" height="11.2"/><polygon points="1.4,1.4 10.5,7 1.4,12.6"/>'
    };

    function svgOf(kind) {
        return '<svg viewBox="0 0 14 14" width="22" height="22" fill="currentColor">' + ICONS[kind] + '</svg>';
    }

    function icon(kind) {
        var i = U.el('span', 'js-ic');
        i.innerHTML = svgOf(kind);
        return i;
    }

    /* Bouton de transport : symbole et texte facultatif, couleurs de JingleStar
     * (cls : nav = gris, go = vert, stop = rouge, amber = pause active). */
    function tbutton(kind, label, cls, m, a, v) {
        var b = U.el('div', 'jb ' + cls);
        b.appendChild(icon(kind));
        if (label) { b.appendChild(U.el('span', 'jb-label', label)); }
        U.tap(b, function () {
            send(m, a, typeof v === 'function' ? v() : v);
            flash(b);
        });
        return b;
    }

    /* Interrupteur de mode avec voyant (Aléatoire, Tout boucler). */
    function chip(label, m, a, get) {
        var c = U.el('div', 'js-chip');
        c.appendChild(U.el('span', 'js-led'));
        c.appendChild(U.el('span', '', label));
        U.tap(c, function () { send(m, a, !get()); flash(c); });
        return c;
    }

    function clock(sec) {
        if (sec === null || sec === undefined || sec < 0) { return ''; }
        var s = Math.round(sec), m = Math.floor(s / 60);
        s = s % 60;
        return m + ':' + (s < 10 ? '0' : '') + s;
    }

    /* Temps d'un pad, au dixième sous la minute comme dans JingleStar. */
    function tenths(sec) {
        sec = Math.max(0, sec);
        if (sec < 60) { return sec.toFixed(1); }
        var s = Math.floor(sec), m = Math.floor(s / 60);
        s = s % 60;
        return m + ':' + (s < 10 ? '0' : '') + s;
    }

    function bar() {
        var track = U.el('div', 'js-bar');
        var fill = U.el('div', 'js-bar-fill');
        track.appendChild(fill);
        return { track: track, fill: fill };
    }

    function setBar(b, p) {
        b.fill.style.width = (p >= 0 ? Math.min(100, p * 100) : 0) + '%';
    }

    /* Couleur d'un pad : sombre au repos (×0,32), vive en lecture (×0,92), comme JingleStar. */
    function padRgb(hex) {
        var m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex || '');
        return m ? [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16)] : [74, 144, 226];
    }

    function padFill(rgb, playing) {
        var k = playing ? 0.92 : 0.32;
        return 'rgb(' + Math.floor(rgb[0] * k) + ',' + Math.floor(rgb[1] * k) + ',' + Math.floor(rgb[2] * k) + ')';
    }

    function header(m) {
        var h = U.el('div', 'js-head');
        h.appendChild(U.el('div', 'js-title', m.name || (T('Module ', 'Module ') + m.n)));
        var kind = m.mode === 'jingle' ? T('Jingles', 'Jingles') : (m.mode === 'playlist' ? T('Playlist', 'Playlist') : T('Cuelist', 'Cuelist'));
        h.appendChild(U.el('div', 'js-kind', kind));
        h.appendChild(tbutton('stop', '', 'stop js-stop', m.n, 'stop'));
        return h;
    }

    /* Pad de jingles : 3 colonnes sur 4 lignes (12 emplacements), comme dans JingleStar. */
    function buildJingles(m, box, e) {
        var grid = U.el('div', 'js-pads');
        e.pads = [];
        U.each(m.jingles, function (j) {
            var pad = U.el('div', 'js-pad' + (j.name ? '' : ' empty'));
            var rgb = padRgb(j.color);
            var num = U.el('div', 'js-pad-num', String(j.s));
            var name = U.el('div', 'js-pad-name', j.name || '');
            var bar = U.el('div', 'js-pad-bar');
            var fill = U.el('div', 'js-pad-fill');
            bar.appendChild(fill);
            var el = U.el('div', 'js-pad-elapsed', '');
            var rem = U.el('div', 'js-pad-remaining', '');
            pad.appendChild(num);
            if (j.name) {
                pad.appendChild(name);
                pad.appendChild(bar);
                pad.appendChild(el);
                pad.appendChild(rem);
                pad.style.background = padFill(rgb, false);
                U.tap(pad, function () { send(m.n, 'jingle/' + j.s + '/toggle'); flash(pad); });
            }
            grid.appendChild(pad);
            e.pads.push({ el: pad, fill: fill, elapsed: el, remaining: rem, rgb: rgb, named: !!j.name, on: null });
        });
        box.appendChild(grid);
    }

    /* Playlist : précédent, GO, pause, stop, suivant, puis Aléatoire et Tout boucler. */
    function buildPlaylist(m, box, e) {
        e.title = U.el('div', 'js-now', '');
        box.appendChild(e.title);
        e.bar = bar();
        box.appendChild(e.bar.track);
        e.time = U.el('div', 'js-time', '');
        box.appendChild(e.time);
        var row = U.el('div', 'js-row js-transport');
        row.appendChild(tbutton('prev', '', 'nav side', m.n, 'playlist/previous'));
        e.play = tbutton('play', 'GO', 'go grow', m.n, 'playlist/play');
        row.appendChild(e.play);
        e.pause = tbutton('pause', '', 'nav mid', m.n, 'playlist/pause');
        row.appendChild(e.pause);
        row.appendChild(tbutton('stop', '', 'stop mid', m.n, 'playlist/stop'));
        row.appendChild(tbutton('next', '', 'nav side', m.n, 'playlist/next'));
        box.appendChild(row);
        var row2 = U.el('div', 'js-row js-chips');
        e.shuffle = chip(T('Aléatoire', 'Shuffle'), m.n, 'playlist/shuffle', function () { return e.shuffleOn; });
        e.loop = chip(T('Tout boucler', 'Loop all'), m.n, 'playlist/loop', function () { return e.loopOn; });
        row2.appendChild(e.shuffle);
        row2.appendChild(e.loop);
        box.appendChild(row2);
    }

    /* Conduite GO : cue en attente, grand GO, puis Précédent, Pause, Arrêter, Suivant. */
    function buildCue(m, box, e) {
        var standby = U.el('div', 'js-standby');
        standby.appendChild(U.el('div', 'js-standby-title', T('SUIVANT', 'NEXT')));
        e.next = U.el('div', 'js-now js-amber', '');
        standby.appendChild(e.next);
        box.appendChild(standby);
        e.bar = bar();
        box.appendChild(e.bar.track);
        e.time = U.el('div', 'js-time', '');
        box.appendChild(e.time);
        var go = U.el('div', 'js-biggo', 'GO');
        U.tap(go, function () { send(m.n, 'go'); flash(go); });
        box.appendChild(go);
        var row = U.el('div', 'js-row js-quad');
        row.appendChild(tbutton('prev', T('Précédent', 'Previous'), 'nav', m.n, 'cue/previous'));
        e.pause = tbutton('pause', 'Pause', 'nav', m.n, 'cue/pause');
        e.pauseLabel = e.pause.lastChild;
        row.appendChild(e.pause);
        row.appendChild(tbutton('stop', T('Arrêter', 'Stop'), 'stop', m.n, 'stop'));
        row.appendChild(tbutton('next', T('Suivant', 'Next'), 'nav', m.n, 'cue/next'));
        box.appendChild(row);
    }

    /* Ce qui change la structure : modules, modes, nombre de jingles, leurs noms et couleurs. */
    function structure(list) {
        var s = [];
        U.each(list, function (m) {
            var j = [];
            U.each(m.jingles || [], function (x) { j.push(x.s + ':' + x.name + ':' + x.color); });
            s.push(m.n + '|' + m.name + '|' + m.mode + '|' + j.join(','));
        });
        return s.join(';');
    }

    function build(list) {
        U.empty(root);
        mods = {};
        var top = U.el('div', 'js-top');
        top.appendChild(tbutton('stop', T('Tout arrêter', 'Stop all'), 'stop js-stopall', 0, 'stop_all'));
        root.appendChild(top);
        U.each(list, function (m) {
            var box = U.el('div', 'js-module');
            var e = { box: box };
            box.appendChild(header(m));
            if (m.mode === 'jingle') { buildJingles(m, box, e); }
            else if (m.mode === 'playlist') { buildPlaylist(m, box, e); }
            else { buildCue(m, box, e); }
            root.appendChild(box);
            mods[m.n] = e;
        });
    }

    function update(m) {
        var e = mods[m.n], i;
        if (!e) { return; }
        if (m.mode === 'jingle') {
            for (i = 0; i < m.jingles.length && i < e.pads.length; i++) {
                var j = m.jingles[i], p = e.pads[i];
                if (!p.named) { continue; }
                var on = !!j.on;
                if (p.on !== on) {
                    p.on = on;
                    p.el.style.background = padFill(p.rgb, on);
                    U.setClass(p.el, 'on', on);
                }
                if (on) {
                    p.fill.style.width = (j.p >= 0 ? Math.min(100, j.p * 100) : 0) + '%';
                    /* Le PC donne l'avancement et le reste : on en tire le temps écoulé. */
                    var total = j.r >= 0 && j.p >= 0 && j.p < 1 ? j.r / (1 - j.p) : -1;
                    U.text(p.elapsed, total >= 0 ? tenths(total * j.p) : '');
                    U.text(p.remaining, j.r >= 0 ? '-' + tenths(j.r) : T('BOUCLE', 'LOOP'));
                } else {
                    p.fill.style.width = '0%';
                    U.text(p.elapsed, '');
                    U.text(p.remaining, '');
                }
            }
        } else if (m.mode === 'playlist') {
            var pl = m.pl;
            U.text(e.title, pl.title || T('Aucun morceau', 'No track'));
            setBar(e.bar, pl.on ? pl.p : -1);
            U.text(e.time, (pl.paused ? T('En pause', 'Paused') + ' · ' : '') + (pl.on ? clock(pl.r) : '') + (pl.tracks ? '  (' + (pl.track || '–') + '/' + pl.tracks + ')' : ''));
            U.setClass(e.pause, 'amber', !!pl.paused);
            e.shuffleOn = !!pl.shuffle;
            e.loopOn = !!pl.loop;
            U.setClass(e.shuffle, 'on', e.shuffleOn);
            U.setClass(e.loop, 'on', e.loopOn);
        } else {
            var c = m.cue;
            U.text(e.next, c.name ? c.name : T('Fin de la conduite', 'End of cuelist'));
            U.setClass(e.pause, 'amber', !!c.paused);
            U.text(e.pauseLabel, c.paused ? T('Reprendre', 'Resume') : 'Pause');
            if (e.pausedShown !== !!c.paused) {
                e.pausedShown = !!c.paused;
                e.pause.firstChild.innerHTML = svgOf(c.paused ? 'play' : 'pause');
            }
            setBar(e.bar, c.playing > 0 ? c.p : -1);
            U.text(e.time, c.playing > 0 ? (c.paused ? T('En pause · ', 'Paused · ') : '') + (c.playing_name || '') + ' ' + clock(c.r) : '');
        }
    }

    function message(text, hint) {
        U.empty(root);
        sig = '';
        mods = {};
        root.appendChild(U.el('div', 'empty', text));
        if (hint) { root.appendChild(U.el('div', 'empty small', hint)); }
    }

    function render(d) {
        if (!d || d.ok === undefined) {
            failures++;
            if (failures > 2) { message(T('Le PC ne répond pas.', 'The PC is not answering.')); }
            return;
        }
        failures = 0;
        if (d.none) {
            message(T('Aucune cible JingleStar dans les réglages d’OldStar.', 'No JingleStar target in OldStar settings.'));
            return;
        }
        if (!d.ok) {
            message(
                T('JingleStar ne répond pas.', 'JingleStar is not answering.'),
                T('Dans JingleStar : Télécommandes → OSC, activez OSC et OSCQuery (port 8001). ', 'In JingleStar: Remotes → OSC, enable OSC and OSCQuery (port 8001). ') + (d.err || '')
            );
            return;
        }
        var list = d.modules || [];
        if (!list.length) {
            message(T('Aucun module à piloter (les modules Texte sont ignorés).', 'No module to control (Text modules are ignored).'));
            return;
        }
        var s = structure(list);
        if (s !== sig) {
            sig = s;
            build(list);
        }
        U.each(list, update);
    }

    function poll() {
        OS.transport.get('/jingle', function (d) {
            if (visible) { render(d); }
        });
    }

    OS.tabs = OS.tabs || [];
    OS.tabs.push({
        id: 'jingle',
        label: 'JingleStar',
        visible: function (snap) {
            var i, t = snap.targets || [];
            for (i = 0; i < t.length; i++) { if (t[i].jingle) { return true; } }
            return false;
        },
        init: function (p) {
            pane = p;
            U.setClass(pane, 'jingle', true);
            root = U.el('div', 'js-root');
            pane.appendChild(root);
            message(T('Recherche de JingleStar…', 'Looking for JingleStar…'));
        },
        show: function (on) {
            visible = on;
            if (timer) { window.clearInterval(timer); timer = null; }
            if (on) {
                poll();
                timer = window.setInterval(poll, 600);
            }
        }
    });
}());
