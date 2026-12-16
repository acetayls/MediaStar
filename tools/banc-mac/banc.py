#!/usr/bin/env python3
"""Banc d'essai de l'affichage vidéo de CueStar sur macOS.

Lance l'une après l'autre les variantes d'affichage (CueStar réel avec ses variables d'essai, et le
prototype proto/proto.swift pour les chemins pas encore dans CueStar : Metal,
AVSampleBufferDisplayLayer, référence AVPlayer), chacune plein écran sur l'écran de sortie avec
le même média. Pendant la lecture, il relève chaque seconde :

- le temps GPU de WindowServer et du lecteur (compteurs `accumulatedGPUTime` d'ioreg, par
  processus, comme le Moniteur d'activité) ;
- leur temps CPU (`ps`) ;
- l'occupation globale du GPU (`Device Utilization %` d'ioreg) ;
- ce que dit le lecteur : images affichées et sautées par seconde, pertes et retards de mpv,
  vitesse de lecture (position du média / temps écoulé, 1,000 attendu).

Résultats : tools/banc-mac/resultats/<date>/ (rapport.md, mesures.jsonl, journaux de chaque essai).

    python3 tools/banc-mac/banc.py                       # toutes les variantes, médias par défaut
    python3 tools/banc-mac/banc.py --liste               # les variantes
    python3 tools/banc-mac/banc.py --variantes cs-,p-metal --duree 30 --repetitions 2
    python3 tools/banc-mac/banc.py --medias "~/Desktop/TestCuestar/MEDIAS/TROPHEES/*.mp4"

Ne pas toucher au Mac pendant les mesures : tout ce qui bouge à l'écran compte dans WindowServer.
"""

import argparse
import datetime
import glob
import json
import os
import re
import signal
import statistics
import subprocess
import sys
import threading
import time

ICI = os.path.dirname(os.path.abspath(__file__))
DEPOT = os.path.abspath(os.path.join(ICI, "..", ".."))
CUESTAR = os.path.join(DEPOT, "target", "release", "cuestar")
PROTO = os.path.join(ICI, "build", "proto")
MEDIAS_DEFAUT = [
    "~/Desktop/TestCuestar/MEDIAS/Talents71 - Boucle logo - V02.mp4",
    "~/Desktop/TestCuestar/MEDIAS/Talents71-GENERIQUE-V04.mp4",
]

# (nom, genre, réglages, description)
VARIANTES = [
    ("repos", "repos", {}, "Rien ne tourne : WindowServer au repos (référence)"),
    # --- CueStar tel quel, avec ses variables d'essai ---
    ("cs-ancien", "cuestar", {"env": {"CUESTAR_GL_LEGACY": "1"}},
     "CueStar, ancien chemin (NSOpenGLContext, flushBuffer)"),
    ("cs-couche", "cuestar",
     {"env": {"CUESTAR_MAC_CALAYER": "1", "CUESTAR_MAC_GRILLE": "1", "CUESTAR_MAC_SANS_SAUT": "1"}},
     "CueStar, couche CALayer + IOSurface, toutes les images (builds avant 1526)"),
    ("cs-1526", "cuestar", {"env": {"CUESTAR_MAC_CALAYER": "1", "CUESTAR_MAC_GRILLE": "1"}},
     "CueStar build 1526 : CALayer, grille régulière, images répétées sautées"),
    ("cs-calayer-vsync", "cuestar", {"env": {"CUESTAR_MAC_CALAYER": "1"}},
     "CueStar, CALayer, calé sur l'écran (CVDisplayLink), images répétées sautées"),
    ("cs-metal-grille", "cuestar", {"env": {"CUESTAR_MAC_GRILLE": "1"}},
     "CueStar, Metal, grille régulière, images répétées sautées"),
    ("cs-metal", "cuestar", {},
     "CueStar actuel : Metal, calé sur l'écran (CVDisplayLink), images répétées sautées"),
    ("cs-metal-sans-espace", "cuestar", {"env": {"CUESTAR_MAC_SANS_ESPACE": "1"}},
     "CueStar, Metal, couche sans espace colorimétrique"),
    ("cs-interpolation", "cuestar", {"prefs": {"interpolation": True}},
     "CueStar actuel, interpolation cochée"),
    ("cs-secours", "cuestar", {"env": {"CUESTAR_SECOURS": "1"}},
     "CueStar, affichage de secours (mpv seul dans la fenêtre)"),
    # --- Prototype : même rendu mpv (OpenGL -> IOSurface), présentation différente ---
    ("p-calayer", "proto", {"args": ["--mode=calayer", "--skip=0"]},
     "Proto CALayer, calé sur l'écran, toutes les images (= cs-couche sans composition)"),
    ("p-calayer-saut", "proto", {"args": ["--mode=calayer", "--skip=1"]},
     "Proto CALayer, calé sur l'écran (CVDisplayLink), images répétées sautées"),
    ("p-calayer-son", "proto", {"args": ["--mode=calayer", "--sync=audio"]},
     "Proto CALayer, synchro sur le son, une présentation par image du média"),
    ("p-metal-saut", "proto", {"args": ["--mode=metal", "--skip=1"]},
     "Proto Metal (CAMetalLayer), calé sur l'écran, images répétées sautées"),
    ("p-metal-son", "proto", {"args": ["--mode=metal", "--sync=audio"]},
     "Proto Metal (CAMetalLayer), synchro sur le son"),
    ("p-avsbdl-saut", "proto", {"args": ["--mode=avsbdl", "--skip=1"]},
     "Proto AVSampleBufferDisplayLayer, calé sur l'écran, images répétées sautées"),
    ("p-avsbdl-son", "proto", {"args": ["--mode=avsbdl", "--sync=audio"]},
     "Proto AVSampleBufferDisplayLayer, synchro sur le son"),
    ("p-avplayer", "proto", {"args": ["--mode=avplayer"]},
     "Référence sans mpv : AVPlayerLayer (le mieux que macOS sait faire)"),
]


# ---------------------------------------------------------------------------- mesures système

def pids_de(nom):
    r = subprocess.run(["pgrep", "-x", nom], capture_output=True, text=True)
    return [int(x) for x in r.stdout.split()]


def pid_de(nom):
    r = subprocess.run(["pgrep", "-x", nom], capture_output=True, text=True)
    pids = [int(x) for x in r.stdout.split()]
    return pids[0] if pids else None


def temps_cpu(pids):
    """Temps CPU cumulé (s) de chaque pid."""
    if not pids:
        return {}
    r = subprocess.run(["ps", "-o", "pid=,time=", "-p", ",".join(str(p) for p in pids)],
                       capture_output=True, text=True)
    out = {}
    for ligne in r.stdout.splitlines():
        champs = ligne.split()
        if len(champs) != 2:
            continue
        s = 0.0
        for part in champs[1].replace(",", ".").split(":"):
            s = s * 60 + float(part)
        out[int(champs[0])] = s
    return out


RE_CREATEUR = re.compile(r'"IOUserClientCreator" = "pid (\d+),')
RE_GPU = re.compile(r'"accumulatedGPUTime"=(\d+)')
RE_UTIL = re.compile(r'"Device Utilization %"=(\d+)')


def temps_gpu():
    """Temps GPU cumulé (ns) par pid, d'après les clients du pilote graphique (un bloc par client,
    où « AppUsage » précède « IOUserClientCreator »)."""
    r = subprocess.run(["ioreg", "-c", "AGXDeviceUserClient", "-r", "-l", "-w0"],
                       capture_output=True, text=True)
    out = {}
    for bloc in r.stdout.split("+-o AGXDeviceUserClient"):
        m = RE_CREATEUR.search(bloc)
        if m:
            pid = int(m.group(1))
            out[pid] = out.get(pid, 0) + sum(int(x) for x in RE_GPU.findall(bloc))
    return out


def occupation_gpu():
    r = subprocess.run(["ioreg", "-r", "-d", "1", "-c", "IOAccelerator", "-w0"],
                       capture_output=True, text=True)
    m = RE_UTIL.search(r.stdout)
    return int(m.group(1)) if m else None


class Releveur(threading.Thread):
    """Relève CPU et GPU de WindowServer et des pids de l'essai, une fois par seconde."""

    def __init__(self, pids_appli):
        super().__init__(daemon=True)
        self.pids_appli = pids_appli  # fonction -> liste de pids
        self.ws = pid_de("WindowServer")
        self.stop = threading.Event()
        self.echantillons = []

    def lire(self):
        apps = self.pids_appli()
        vt = pids_de("VTDecoderXPCService")
        pids = [p for p in [self.ws] + apps + vt if p]
        return time.monotonic(), apps, temps_cpu(pids), temps_gpu(), occupation_gpu(), vt

    def run(self):
        prec = self.lire()
        while not self.stop.wait(1.0):
            cur = self.lire()
            dt = cur[0] - prec[0]
            if dt <= 0:
                continue

            def cpu(p):
                a, b = prec[2].get(p), cur[2].get(p)
                return 100.0 * (b - a) / dt if a is not None and b is not None else 0.0

            def gpu(p):
                a, b = prec[3].get(p), cur[3].get(p)
                return 100.0 * (b - a) / (dt * 1e9) if a is not None and b is not None else 0.0

            self.echantillons.append({
                "ws_cpu": cpu(self.ws), "ws_gpu": gpu(self.ws),
                "app_cpu": sum(cpu(p) for p in cur[1]), "app_gpu": sum(gpu(p) for p in cur[1]),
                "vt_cpu": sum(cpu(p) for p in cur[5]), "vt_gpu": sum(gpu(p) for p in cur[5]),
                "gpu_total": cur[4],
            })
            prec = cur

    def resume(self):
        e = self.echantillons
        if not e:
            return {}
        out = {}
        for k in ["ws_cpu", "ws_gpu", "app_cpu", "app_gpu", "vt_cpu", "vt_gpu", "gpu_total"]:
            v = [x[k] for x in e if x[k] is not None]
            out[k] = statistics.mean(v) if v else None
            out[k + "_max"] = max(v) if v else None
        out["echantillons"] = len(e)
        return out


# ---------------------------------------------------------------------------- essais

def descendants(pid):
    """Le processus et ses enfants (CueStar peut lancer des processus d'aide)."""
    out = [pid]
    r = subprocess.run(["pgrep", "-P", str(pid)], capture_output=True, text=True)
    for x in r.stdout.split():
        out += descendants(int(x))
    return out


def essai_repos(media, args, journal):
    rel = Releveur(lambda: [])
    rel.start()
    time.sleep(args.duree)
    rel.stop.set()
    rel.join()
    return rel.resume(), {}


def essai_proto(media, reglages, args, journal):
    cmd = [PROTO, "--media=" + media, "--secs=%g" % args.duree, "--warm=%g" % args.chauffe] + reglages["args"]
    with open(journal, "w") as err:
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=err, text=True)
        time.sleep(args.chauffe + 0.5)
        rel = Releveur(lambda: descendants(p.pid) if p.poll() is None else [])
        rel.start()
        try:
            sortie, _ = p.communicate(timeout=args.duree + args.chauffe + 30)
        except subprocess.TimeoutExpired:
            p.kill()
            sortie, _ = p.communicate()
        rel.stop.set()
        rel.join()
    lecteur = {}
    for ligne in sortie.splitlines():
        if ligne.startswith("RESULT "):
            lecteur = json.loads(ligne[7:])
    if not lecteur:
        lecteur = {"erreur": "pas de résultat (voir %s)" % os.path.basename(journal)}
    return rel.resume(), lecteur


RE_STAT = re.compile(r"affichages (\d+) sautées (\d+)")


def essai_cuestar(media, reglages, args, journal):
    prefs = {"volume": 0.0}
    prefs.update(reglages.get("prefs", {}))
    env = dict(os.environ, CUESTAR_DEBUG="1")
    env.update(reglages.get("env", {}))
    err = open(journal, "w")
    p = subprocess.Popen([CUESTAR, "--output", json.dumps(prefs)], stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env, bufsize=1)
    etat = {"positions": [], "drops": None, "fps": None, "pret": threading.Event(),
            "mesure": threading.Event(), "affichages": [], "sautees": [], "duree": None,
            "evenements": []}

    def lire_sortie():
        for ligne in p.stdout:
            try:
                ev = json.loads(ligne)
            except ValueError:
                continue
            t = time.monotonic()
            if isinstance(ev, dict):
                if "Ready" in ev:
                    etat["pret"].set()
                elif "Position" in ev:
                    etat["duree"] = ev["Position"].get("duration")
                    if etat["mesure"].is_set():
                        etat["positions"].append((t, ev["Position"]["time"]))
                    continue
                elif "Drops" in ev:
                    etat["drops"] = ev["Drops"]
                elif "Fps" in ev:
                    etat["fps"] = ev["Fps"]
            etat["evenements"].append(ev)

    def lire_erreurs():
        for ligne in p.stderr:
            err.write(ligne)
            m = RE_STAT.search(ligne)
            if m and etat["mesure"].is_set():
                etat["affichages"].append(int(m.group(1)))
                etat["sautees"].append(int(m.group(2)))

    threading.Thread(target=lire_sortie, daemon=True).start()
    threading.Thread(target=lire_erreurs, daemon=True).start()

    def envoyer(v):
        try:
            p.stdin.write(json.dumps(v) + "\n")
            p.stdin.flush()
        except (BrokenPipeError, OSError):
            pass

    if not etat["pret"].wait(20):
        p.kill()
        err.close()
        return {}, {"erreur": "la sortie CueStar n'a pas démarré (voir %s)" % os.path.basename(journal)}
    envoyer({"Load": {"path": media, "paused": False, "looping": True, "hold": False,
                      "transition": {"kind": "Cut", "secs": 0.0}, "signal_end": False}})
    time.sleep(args.chauffe)
    drops0 = dict(etat["drops"] or {"dropped": 0, "delayed": 0})
    etat["mesure"].set()
    rel = Releveur(lambda: descendants(p.pid) if p.poll() is None else [])
    rel.start()
    time.sleep(args.duree)
    rel.stop.set()
    rel.join()
    etat["mesure"].clear()
    drops1 = dict(etat["drops"] or {"dropped": 0, "delayed": 0})
    envoyer("Quit")
    try:
        p.wait(5)
    except subprocess.TimeoutExpired:
        p.send_signal(signal.SIGKILL)
        p.wait()
    err.close()

    # Vitesse : avance du média (boucles comprises) / temps écoulé.
    pos = etat["positions"]
    vitesse = None
    if len(pos) >= 2:
        avance = 0.0
        for (t0, a), (t1, b) in zip(pos, pos[1:]):
            d = b - a
            if d < -0.5 and etat["duree"]:
                d += etat["duree"]
            avance += d
        if pos[-1][0] > pos[0][0]:
            vitesse = avance / (pos[-1][0] - pos[0][0])
    n = max(len(etat["affichages"]), 1)
    lecteur = {
        "presented_per_s": sum(etat["affichages"]) / n if etat["affichages"] else None,
        "skipped_per_s": sum(etat["sautees"]) / n if etat["sautees"] else None,
        "frame-drop-count": drops1.get("dropped", 0) - drops0.get("dropped", 0),
        "vo-delayed-frame-count": drops1.get("delayed", 0) - drops0.get("delayed", 0),
        "speed": vitesse,
        "fps": etat["fps"],
    }
    return rel.resume(), lecteur


# ---------------------------------------------------------------------------- rapport

def f(v, fmt="%.1f"):
    return "—" if v is None else fmt % v


def tableau(lignes):
    t = ["| Variante | WindowServer GPU % | WindowServer CPU % | Lecteur GPU % | Lecteur CPU % "
         "| Décodeur VT GPU/CPU % | GPU total % | Affichées/s | Sautées/s | Pertes | Retards | Vitesse |",
         "|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in lignes:
        s, l = r["systeme"], r["lecteur"]
        if "erreur" in l:
            t.append("| %s | %s |  |  |  |  |  |  |  |  |  |  |" % (r["variante"], l["erreur"]))
            continue
        t.append("| %s | %s | %s | %s | %s | %s / %s | %s | %s | %s | %s | %s | %s |" % (
            r["variante"], f(s.get("ws_gpu")), f(s.get("ws_cpu")), f(s.get("app_gpu")),
            f(s.get("app_cpu")), f(s.get("vt_gpu")), f(s.get("vt_cpu")), f(s.get("gpu_total"), "%.0f"), f(l.get("presented_per_s")),
            f(l.get("skipped_per_s")), f(l.get("frame-drop-count"), "%d"),
            f(l.get("vo-delayed-frame-count"), "%d"), f(l.get("speed"), "%.3f")))
    return "\n".join(t)


def moyenne_repetitions(essais):
    """Regroupe les répétitions d'une même variante sur un même média (moyennes)."""
    groupes = {}
    for e in essais:
        groupes.setdefault((e["media"], e["variante"]), []).append(e)
    out = []
    for (media, var), es in groupes.items():
        def moy(cle, src):
            v = [e[src].get(cle) for e in es if isinstance(e[src].get(cle), (int, float))]
            return statistics.mean(v) if v else None
        sys_ = {k: moy(k, "systeme") for k in ["ws_gpu", "ws_cpu", "app_gpu", "app_cpu", "vt_gpu", "vt_cpu", "gpu_total"]}
        lec = {k: moy(k, "lecteur") for k in ["presented_per_s", "skipped_per_s", "frame-drop-count",
                                             "vo-delayed-frame-count", "speed"]}
        erreurs = [e["lecteur"]["erreur"] for e in es if "erreur" in e["lecteur"]]
        if erreurs and len(erreurs) == len(es):
            lec = {"erreur": erreurs[0]}
        out.append({"media": media, "variante": var, "systeme": sys_, "lecteur": lec})
    return out


def ecrire_rapport(dossier, essais, args, descriptions):
    lignes = ["# Banc d'affichage CueStar macOS", "",
              "Mesuré le %s · %g s de mesure après %g s de chauffe · %d répétition(s)." % (
                  datetime.datetime.now().strftime("%d/%m/%Y %H:%M"), args.duree, args.chauffe,
                  args.repetitions), "",
              "GPU et CPU en % d'un cœur ou du GPU entier, moyennes sur la mesure. « Vitesse » : "
              "avance du média / temps écoulé (1,000 = vitesse juste). Pertes et retards : compteurs "
              "de mpv pendant la mesure.", ""]
    regroupes = moyenne_repetitions(essais)
    for media in dict.fromkeys(e["media"] for e in regroupes):
        lignes += ["## " + os.path.basename(media), "",
                   tableau([e for e in regroupes if e["media"] == media]), ""]
    lignes += ["## Variantes", ""] + ["- `%s` : %s" % (n, d) for n, d in descriptions.items()]
    chemin = os.path.join(dossier, "rapport.md")
    with open(chemin, "w") as fh:
        fh.write("\n".join(lignes) + "\n")
    return chemin


# ---------------------------------------------------------------------------- principal

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--medias", nargs="*", help="fichiers ou motifs (défaut : boucle logo et générique Talents71)")
    ap.add_argument("--variantes", help="noms ou débuts de noms séparés par des virgules (défaut : toutes)")
    ap.add_argument("--duree", type=float, default=20, help="secondes de mesure par essai (défaut 20)")
    ap.add_argument("--chauffe", type=float, default=4, help="secondes avant la mesure (défaut 4)")
    ap.add_argument("--repetitions", type=int, default=1)
    ap.add_argument("--liste", action="store_true", help="affiche les variantes et s'arrête")
    args = ap.parse_args()

    if args.liste:
        for n, g, _, d in VARIANTES:
            print("%-24s %s" % (n, d))
        return
    choix = VARIANTES
    if args.variantes:
        pref = [x.strip() for x in args.variantes.split(",") if x.strip()]
        choix = [v for v in VARIANTES if any(v[0] == x or v[0].startswith(x) for x in pref)]
    medias = []
    for m in args.medias or MEDIAS_DEFAUT:
        trouves = sorted(glob.glob(os.path.expanduser(m)))
        medias += [x for x in trouves if os.path.getsize(x) > 0]
    if not medias:
        sys.exit("aucun média trouvé")
    if any(v[1] == "cuestar" for v in choix) and not os.path.exists(CUESTAR):
        sys.exit("CueStar non construit : cargo build --release -p cuestar")
    if any(v[1] == "proto" for v in choix) and not os.path.exists(PROTO):
        sys.exit("prototype non construit : tools/banc-mac/build.sh")

    dossier = os.path.join(ICI, "resultats", datetime.datetime.now().strftime("%Y%m%d-%H%M"))
    os.makedirs(dossier, exist_ok=True)
    total = len(choix) * len(medias) * args.repetitions
    print("%d essais, environ %d min. Ne touchez pas au Mac pendant les mesures." % (
        total, total * (args.duree + args.chauffe + 6) / 60 + 1))
    essais = []
    n = 0
    # Pas d'économiseur d'écran ni de mise en veille pendant les mesures : le fond animé
    # (WallpaperAerialsExtension) fait monter WindowServer à 7 % de GPU et 35 % de CPU.
    eveil = subprocess.Popen(["caffeinate", "-d", "-i", "-u"])
    try:
        mesurer(choix, medias, args, dossier, essais, total)
    finally:
        eveil.terminate()
    chemin = ecrire_rapport(dossier, essais, args, {v[0]: v[3] for v in choix})
    print("\n" + open(chemin).read())
    print("Rapport : " + chemin)


def mesurer(choix, medias, args, dossier, essais, total):
    n = 0
    with open(os.path.join(dossier, "mesures.jsonl"), "w") as mesures:
        for rep in range(args.repetitions):
            for media in medias:
                for nom, genre, reglages, _ in choix:
                    n += 1
                    journal = os.path.join(dossier, "%s-%s-%d.log" % (
                        nom, re.sub(r"[^A-Za-z0-9]+", "_", os.path.basename(media))[:30], rep + 1))
                    print("[%d/%d] %s · %s" % (n, total, nom, os.path.basename(media)), flush=True)
                    if genre == "repos":
                        systeme, lecteur = essai_repos(media, args, journal)
                    elif genre == "proto":
                        systeme, lecteur = essai_proto(media, reglages, args, journal)
                    else:
                        systeme, lecteur = essai_cuestar(media, reglages, args, journal)
                    e = {"variante": nom, "media": media, "repetition": rep + 1,
                         "systeme": systeme, "lecteur": lecteur}
                    essais.append(e)
                    mesures.write(json.dumps(e, ensure_ascii=False) + "\n")
                    mesures.flush()
                    print("    WindowServer GPU %s %% · lecteur GPU %s %% · affichées/s %s · vitesse %s%s" % (
                        f(systeme.get("ws_gpu")), f(systeme.get("app_gpu")),
                        f(lecteur.get("presented_per_s")), f(lecteur.get("speed"), "%.3f"),
                        (" · " + lecteur["erreur"]) if "erreur" in lecteur else ""), flush=True)
                    time.sleep(2)  # WindowServer se calme entre deux essais


if __name__ == "__main__":
    main()
