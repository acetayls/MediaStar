/* OldStar : onglet Companion. L'émulateur web de Bitfocus Companion (http://adresse:port/emulator)
 * dans la page, chargé à la première ouverture de l'onglet puis gardé (le changement d'onglet ne
 * le recharge pas). Adresse vide dans les réglages : le PC d'OldStar, tel que la tablette le joint.
 */
(function () {
    'use strict';

    var U = OS.u;
    var pane = null;
    var frame = null;
    var open = null;   /* lien « Ouvrir à part » */
    var url = '';
    var shown = false;

    function urlOf(c) {
        if (!c) { return ''; }
        var host = c.host || window.location.hostname;
        if (host.indexOf(':') >= 0 && host.charAt(0) !== '[') { host = '[' + host + ']'; }
        return 'http://' + host + ':' + (c.port || 8000) + '/emulator';
    }

    /* Charge l'émulateur si l'onglet est affiché et que l'adresse a changé. */
    function load(force) {
        if (!frame || !shown || !url) { return; }
        if (force || frame.getAttribute('data-url') !== url) {
            frame.setAttribute('data-url', url);
            frame.src = url;
        }
    }

    OS.tabs = OS.tabs || [];
    OS.tabs.push({
        id: 'companion',
        label: 'Companion',
        visible: function (snap) { return !!snap.companion; },
        init: function (p) {
            pane = p;
            U.setClass(pane, 'fixed', true);
            U.setClass(pane, 'companion-pane', true);
            var bar = U.el('div', 'companion-bar');
            var again = U.el('div', 'btn', OS.t('Recharger', 'Reload'));
            U.tap(again, function () { load(true); });
            bar.appendChild(again);
            open = U.el('a', 'btn companion-open', OS.t('Ouvrir à part', 'Open separately'));
            open.target = '_blank';
            open.rel = 'noopener';
            bar.appendChild(open);
            bar.appendChild(U.el('div', 'companion-note', OS.t(
                'Page vide ? Vérifiez que Companion est lancé, ou ouvrez-le à part.',
                'Blank page? Check that Companion is running, or open it separately.')));
            pane.appendChild(bar);
            frame = document.createElement('iframe');
            frame.className = 'companion-frame';
            frame.setAttribute('frameborder', '0');
            frame.setAttribute('allow', 'fullscreen');
            pane.appendChild(frame);
        },
        show: function (on) {
            shown = on;
            if (on) { load(false); }
        },
        build: function (snap) {
            url = urlOf(snap.companion);
            if (open) { open.href = url || '#'; }
            load(false);
        }
    });
}());
