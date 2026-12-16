#!/usr/bin/env python3
"""Banc d'essai de l'affichage vidéo de CueStar sous Windows.

Équivalent de tools/banc-mac/banc.py. Lance la sortie réelle de CueStar (`cuestar.exe --output`,
pilotée comme par la régie) plein écran sur l'écran de sortie avec un média, et relève chaque
seconde :

- le temps GPU de CueStar et de `dwm.exe` (compteurs « GPU Engine » par processus, comme la colonne
  GPU du Gestionnaire des tâches) et leur temps CPU ;
- l'occupation globale du GPU (moteur 3D, tous processus) ;
- ce que dit le lecteur : images affichées et sautées par seconde, pertes et retards de mpv, vitesse
  de lecture (position du média / temps écoulé, 1,000 attendu) ;
- si PresentMon est installé : le mode de présentation (« Hardware: Independent Flip » ou
  « Composed: Flip »), le nombre de présentations par seconde et les images perdues.

Résultats : tools/banc-windows/resultats/<date>-<nom>/ (rapport.md, mesures.jsonl, journaux).

    python tools/banc-windows/banc.py --nom avant
    python tools/banc-windows/banc.py --nom apres --exe E:/autre/cuestar.exe
    python tools/banc-windows/banc.py --liste
    python tools/banc-windows/banc.py --medias "C:/Users/Stonike/Desktop/*.mp4" --duree 30 --repetitions 2

Ne pas toucher au PC pendant les mesures : tout ce qui bouge à l'écran compte dans dwm.exe.
PresentMon exige une console en administrateur (ou le groupe « Performance Log Users »).
"""

import argparse
import csv
import datetime
import glob
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import threading
import time

for _flux in (sys.stdout, sys.stderr):
    try:
        _flux.reconfigure(encoding="utf-8")
    except Exception:
        pass

ICI = os.path.dirname(os.path.abspath(__file__))
DEPOT = os.path.abspath(os.path.join(ICI, "..", ".."))
EXE_DEFAUT = os.path.join(DEPOT, "target", "release", "cuestar.exe")
LIBMPV_DEFAUT = r"C:\Program Files\MediaStar"
MEDIAS_DEFAUT = [os.path.expanduser("~/Desktop/bbb_sunflower_1080p_30fps_normal.mp4")]
SAMPLER = os.path.join(ICI, "sampler.ps1")

# (nom, genre, réglages, description)
VARIANTES = [
    ("repos", "repos", {}, "Rien ne tourne : dwm.exe au repos (référence)"),
    ("cs-actuel", "cuestar", {}, "CueStar tel que construit (D3D11, chaîne « flip »)"),
    ("cs-resample", "cuestar", {"prefs": {"cadence": "Resample"}},
     "CueStar, calage sur l'écran (display-resample) : mpv livre une image par rafraîchissement"),
    ("cs-interpolation", "cuestar", {"prefs": {"interpolation": True}},
     "CueStar, interpolation cochée"),
    ("cs-secours", "cuestar", {"env": {"CUESTAR_SECOURS": "1"}},
     "CueStar, affichage de secours (mpv seul dans la fenêtre)"),
    # Lecteurs mpv autres que CueStar (option --mpv : chemin de mpv.exe), même média, plein écran
    # sur l'écran de sortie, son coupé.
    ("mpv-defaut", "externe", {"args": []}, "mpv.exe avec ses réglages par défaut"),
    ("mpv-hwdec", "externe", {"args": ["--hwdec=d3d11va"]}, "mpv.exe, décodage GPU d3d11va"),
    ("mpv-hwdec-resample", "externe",
     {"args": ["--hwdec=d3d11va", "--video-sync=display-resample"]},
     "mpv.exe, décodage GPU, calage sur l'écran (comme cs-resample)"),
    ("mpv-leger", "externe",
     {"args": ["--hwdec=d3d11va", "--profile=fast", "--vo=gpu", "--gpu-api=d3d11"]},
     "mpv.exe, rendu léger (profil fast, vo=gpu)"),
]
DEFAUT = ["repos", "cs-actuel"]


# ---------------------------------------------------------------------------- mesures système

def pwsh():
    return shutil.which("pwsh") or shutil.which("powershell") or "powershell"


def infos_machine():
    cmd = ("Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name + ' (' + "
           "$_.CurrentHorizontalResolution + 'x' + $_.CurrentVerticalResolution + ' @ ' + "
           "$_.CurrentRefreshRate + ' Hz)' }")
    r = subprocess.run([pwsh(), "-NoProfile", "-Command", cmd], capture_output=True, text=True)
    return [x.strip() for x in r.stdout.splitlines() if x.strip()]


class Releveur:
    """Lance sampler.ps1 et recueille ses échantillons (un par seconde environ)."""

    def __init__(self, pid):
        self.proc = subprocess.Popen(
            [pwsh(), "-NoProfile", "-File", SAMPLER, "-RootPid", str(pid or 0)],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf-8")
        self.echantillons = []
        self.fil = threading.Thread(target=self._lire, daemon=True)
        self.fil.start()

    def _lire(self):
        for ligne in self.proc.stdout:
            try:
                self.echantillons.append(json.loads(ligne))
            except ValueError:
                pass

    def arreter(self):
        self.proc.kill()
        self.fil.join(2)

    @staticmethod
    def gpu(d):
        """Comme le Gestionnaire des tâches : le moteur le plus chargé, tous moteurs d'un même type
        additionnés."""
        return max(d.values()) if d else 0.0

    def resume(self):
        e = self.echantillons
        # Le premier échantillon sert de départ au calcul du CPU ; le compteur GPU, lui, est déjà
        # un pourcentage.
        if len(e) < 2:
            return {}
        cpu = {"app": [], "dwm": []}
        for a, b in zip(e, e[1:]):
            dt = b["t"] - a["t"]
            if dt > 0:
                for k in cpu:
                    cpu[k].append(100.0 * (b["cpu"][k] - a["cpu"][k]) / dt)
        out = {}
        for k in ("app", "dwm"):
            g = [self.gpu(x["gpu"].get(k) or {}) for x in e[1:]]
            out[k + "_gpu"] = statistics.mean(g)
            out[k + "_gpu_max"] = max(g)
            out[k + "_cpu"] = statistics.mean(cpu[k]) if cpu[k] else None
            out[k + "_cpu_max"] = max(cpu[k]) if cpu[k] else None
        tot = [(x.get("total") or {}).get("3d", 0.0) for x in e[1:]]
        out["gpu_total"] = statistics.mean(tot)
        out["gpu_total_max"] = max(tot)
        out["echantillons"] = len(e) - 1
        return out


# ---------------------------------------------------------------------------- PresentMon

def trouver_presentmon(choix):
    if choix == "non":
        return None
    if choix:
        return choix if os.path.exists(choix) else shutil.which(choix)
    for nom in ("presentmon", "PresentMon", "PresentMon-2.6.1-x64", "PresentMon-x64"):
        p = shutil.which(nom)
        if p:
            return p
    for motif in (r"C:\Program Files\Intel\PresentMon\*.exe", r"C:\Program Files\PresentMon*\*.exe",
                  os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\WinGet\Packages\Intel.PresentMon*\*.exe")):
        for p in glob.glob(motif):
            if "console" in p.lower() or "presentmon" in os.path.basename(p).lower():
                return p
    return None


class PresentMon:
    """Enregistre les présentations de cuestar.exe pendant la mesure (CSV de PresentMon 2.x)."""

    def __init__(self, exe, nom_processus, secondes, csv_path):
        self.csv_path = csv_path
        self.secondes = secondes
        self.proc = subprocess.Popen(
            [exe, "--process_name", nom_processus, "--output_file", csv_path,
             "--timed", str(int(secondes)), "--terminate_after_timed", "--no_console_stats",
             "--stop_existing_session"],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    def resultat(self):
        try:
            sortie, _ = self.proc.communicate(timeout=self.secondes + 20)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            sortie, _ = self.proc.communicate()
        if not os.path.exists(self.csv_path):
            return {"erreur": "PresentMon n'a rien écrit : %s" % (sortie or "").strip()[-200:]}
        modes, dropped, n = {}, 0, 0
        with open(self.csv_path, newline="", encoding="utf-8", errors="replace") as fh:
            for ligne in csv.DictReader(fh):
                n += 1
                m = ligne.get("PresentMode") or "?"
                modes[m] = modes.get(m, 0) + 1
                if str(ligne.get("Dropped", "0")).strip() in ("1", "True", "true"):
                    dropped += 1
        if not n:
            return {"erreur": "aucune présentation vue (PresentMon sans droits d'administrateur ?)"}
        return {"presents_par_s": n / self.secondes, "presents": n, "dropped": dropped,
                "modes": {k: v / n for k, v in sorted(modes.items(), key=lambda kv: -kv[1])}}


# ---------------------------------------------------------------------------- essais

RE_STAT = re.compile(r"affichages (\d+)(?: sautées (\d+))?")


def essai_repos(args, journal, presentmon):
    rel = Releveur(0)
    time.sleep(args.duree + 2)
    rel.arreter()
    return rel.resume(), {}, {}


def essai_externe(media, reglages, args, journal, presentmon):
    """Un autre lecteur mpv (mpv.exe) : même média, plein écran sur l'écran de sortie, son coupé,
    boucle. Seuls le GPU, le CPU et la présentation sont relevés (pas de statistiques du lecteur)."""
    if not args.mpv or not os.path.exists(args.mpv):
        return {}, {"erreur": "mpv.exe introuvable (option --mpv)"}, {}
    cmd = [args.mpv, "--fs", "--fs-screen-name=" + (args.ecran or r"\\.\DISPLAY1"),
           "--loop-file=inf", "--volume=0", "--no-input-default-bindings", "--no-osc",
           "--osd-level=0", "--no-terminal", "--force-window=yes"] + reglages["args"] + [media]
    p = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL)
    time.sleep(args.chauffe)
    if p.poll() is not None:
        return {}, {"erreur": "mpv s'est arrêté (code %s)" % p.returncode}, {}
    pm = None
    if presentmon:
        pm = PresentMon(presentmon, os.path.basename(args.mpv), args.duree,
                        journal.replace(".log", ".presentmon.csv"))
    rel = Releveur(p.pid)
    time.sleep(args.duree + 2)
    rel.arreter()
    pm_res = pm.resultat() if pm else {}
    p.kill()
    p.wait()
    return rel.resume(), {}, pm_res


def essai_cuestar(media, reglages, args, journal, presentmon):
    prefs = {"volume": 0.0}
    if args.ecran:
        prefs["screen"] = args.ecran
    prefs.update(reglages.get("prefs", {}))
    env = dict(os.environ, CUESTAR_DEBUG="1")
    env["PATH"] = args.libmpv + os.pathsep + env.get("PATH", "")
    env.update(args.env_dict)
    env.update(reglages.get("env", {}))
    err = open(journal, "w", encoding="utf-8")
    p = subprocess.Popen([args.exe, "--output", json.dumps(prefs)], stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                         encoding="utf-8", env=env, bufsize=1)
    etat = {"positions": [], "drops": None, "fps": None, "pret": threading.Event(),
            "mesure": threading.Event(), "affichages": [], "sautees": [], "duree": None,
            "erreurs": []}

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
                elif "Drops" in ev:
                    etat["drops"] = ev["Drops"]
                elif "Fps" in ev:
                    etat["fps"] = ev["Fps"]
                elif "Error" in ev:
                    etat["erreurs"].append(ev["Error"])

    def lire_erreurs():
        for ligne in p.stderr:
            err.write(ligne)
            m = RE_STAT.search(ligne)
            if m and etat["mesure"].is_set():
                etat["affichages"].append(int(m.group(1)))
                etat["sautees"].append(int(m.group(2) or 0))

    threading.Thread(target=lire_sortie, daemon=True).start()
    threading.Thread(target=lire_erreurs, daemon=True).start()

    def envoyer(v):
        try:
            p.stdin.write(json.dumps(v) + "\n")
            p.stdin.flush()
        except (BrokenPipeError, OSError):
            pass

    if not etat["pret"].wait(30):
        p.kill()
        err.close()
        return {}, {"erreur": "la sortie CueStar n'a pas démarré (voir %s)" % os.path.basename(journal)}, {}
    envoyer({"Load": {"path": media, "paused": False, "looping": True, "hold": False,
                      "transition": {"kind": "Cut", "secs": 0.0}, "signal_end": False}})
    time.sleep(args.chauffe)
    drops0 = dict(etat["drops"] or {"dropped": 0, "delayed": 0})
    etat["mesure"].set()
    pm = None
    if presentmon:
        pm = PresentMon(presentmon, os.path.basename(args.exe), args.duree,
                        journal.replace(".log", ".presentmon.csv"))
    rel = Releveur(p.pid)
    time.sleep(args.duree + 2)  # 2 s de plus : le premier échantillon ne sert qu'au calcul du CPU
    rel.arreter()
    pm_res = pm.resultat() if pm else {}
    etat["mesure"].clear()
    drops1 = dict(etat["drops"] or {"dropped": 0, "delayed": 0})
    envoyer("Quit")
    try:
        p.wait(5)
    except subprocess.TimeoutExpired:
        p.kill()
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
    if etat["erreurs"]:
        lecteur["erreurs"] = etat["erreurs"][:3]
    return rel.resume(), lecteur, pm_res


# ---------------------------------------------------------------------------- rapport

def f(v, fmt="%.1f"):
    return "—" if v is None else fmt % v


def mode_dominant(pm):
    if not pm or "erreur" in pm or not pm.get("modes"):
        return "—"
    return ", ".join("%s %.0f %%" % (k, 100 * v) for k, v in list(pm["modes"].items())[:2])


def moyenne_repetitions(essais):
    groupes = {}
    for e in essais:
        groupes.setdefault((e["media"], e["variante"]), []).append(e)
    out = []
    for (media, var), es in groupes.items():
        def moy(cle, src):
            v = [e[src].get(cle) for e in es if isinstance(e[src].get(cle), (int, float))]
            return statistics.mean(v) if v else None
        sys_ = {k: moy(k, "systeme") for k in ["dwm_gpu", "dwm_cpu", "app_gpu", "app_cpu", "gpu_total"]}
        lec = {k: moy(k, "lecteur") for k in ["presented_per_s", "skipped_per_s", "frame-drop-count",
                                             "vo-delayed-frame-count", "speed"]}
        pms = [e["presentmon"] for e in es if e.get("presentmon") and "erreur" not in e["presentmon"]]
        pm = pms[0] if pms else (es[0].get("presentmon") or {})
        if pms:
            pm = dict(pms[0], presents_par_s=statistics.mean(x["presents_par_s"] for x in pms),
                      dropped=statistics.mean(x["dropped"] for x in pms))
        erreurs = [e["lecteur"]["erreur"] for e in es if "erreur" in e["lecteur"]]
        if erreurs and len(erreurs) == len(es):
            lec = {"erreur": erreurs[0]}
        out.append({"media": media, "variante": var, "systeme": sys_, "lecteur": lec, "presentmon": pm})
    return out


def tableau(lignes):
    t = ["| Variante | dwm GPU % | dwm CPU % | Lecteur GPU % | Lecteur CPU % | GPU 3D total % "
         "| Affichées/s | Sautées/s | Pertes | Retards | Vitesse | Présentations/s | Mode de présentation |",
         "|---|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in lignes:
        s, l, pm = r["systeme"], r["lecteur"], r.get("presentmon") or {}
        if "erreur" in l:
            t.append("| %s | %s |  |  |  |  |  |  |  |  |  |  |  |" % (r["variante"], l["erreur"]))
            continue
        t.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            r["variante"], f(s.get("dwm_gpu")), f(s.get("dwm_cpu")), f(s.get("app_gpu")),
            f(s.get("app_cpu")), f(s.get("gpu_total")), f(l.get("presented_per_s")),
            f(l.get("skipped_per_s")), f(l.get("frame-drop-count"), "%d"),
            f(l.get("vo-delayed-frame-count"), "%d"), f(l.get("speed"), "%.3f"),
            f(pm.get("presents_par_s")), mode_dominant(pm)))
    return "\n".join(t)


def ecrire_rapport(dossier, essais, args, descriptions, machine, presentmon):
    lignes = ["# Banc d'affichage CueStar Windows — %s" % args.nom, "",
              "Mesuré le %s · %g s de mesure après %g s de chauffe · %d répétition(s)." % (
                  datetime.datetime.now().strftime("%d/%m/%Y %H:%M"), args.duree, args.chauffe,
                  args.repetitions),
              "Exécutable : `%s` (%s)." % (args.exe, datetime.datetime.fromtimestamp(
                  os.path.getmtime(args.exe)).strftime("%d/%m/%Y %H:%M")) if os.path.exists(args.exe) else "",
              "Machine : " + " ; ".join(machine), "",
              "PresentMon : " + (presentmon or "non trouvé, colonnes de présentation vides"), "",
              "GPU : moteur le plus chargé du processus (comme le Gestionnaire des tâches). CPU en % "
              "d'un cœur. « Vitesse » : avance du média / temps écoulé (1,000 = vitesse juste). "
              "Pertes et retards : compteurs de mpv pendant la mesure.", ""]
    regroupes = moyenne_repetitions(essais)
    for media in dict.fromkeys(e["media"] for e in regroupes):
        lignes += ["## " + os.path.basename(media), "",
                   tableau([e for e in regroupes if e["media"] == media]), ""]
    lignes += ["## Variantes", ""] + ["- `%s` : %s" % (n, d) for n, d in descriptions.items()]
    chemin = os.path.join(dossier, "rapport.md")
    with open(chemin, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lignes) + "\n")
    return chemin


# ---------------------------------------------------------------------------- principal

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--nom", default="essai", help="étiquette du dossier de résultats (avant, apres…)")
    ap.add_argument("--exe", default=EXE_DEFAUT, help="cuestar.exe à mesurer")
    ap.add_argument("--libmpv", default=LIBMPV_DEFAUT, help="dossier de libmpv-2.dll si absente à côté de l'exe")
    ap.add_argument("--medias", nargs="*", help="fichiers ou motifs (défaut : bbb_sunflower 1080p 30 i/s du Bureau)")
    ap.add_argument("--variantes", help="noms ou débuts de noms séparés par des virgules (défaut : repos,cs-actuel)")
    ap.add_argument("--mpv", help="chemin de mpv.exe, pour les variantes mpv-… (comparaison avec d'autres lecteurs)")
    ap.add_argument("--ecran", help="nom du moniteur de sortie (défaut : premier écran secondaire)")
    ap.add_argument("--env", action="append", default=[], metavar="VAR=VALEUR",
                    help="variable d'environnement de plus pour CueStar (répétable)")
    ap.add_argument("--duree", type=float, default=20, help="secondes de mesure par essai (défaut 20)")
    ap.add_argument("--chauffe", type=float, default=5, help="secondes avant la mesure (défaut 5)")
    ap.add_argument("--repetitions", type=int, default=1)
    ap.add_argument("--presentmon", help="chemin de PresentMon, ou « non » pour s'en passer")
    ap.add_argument("--liste", action="store_true", help="affiche les variantes et s'arrête")
    args = ap.parse_args()
    args.env_dict = dict(x.split("=", 1) for x in args.env if "=" in x)

    if args.liste:
        for n, g, _, d in VARIANTES:
            print("%-20s %s%s" % (n, d, "  [défaut]" if n in DEFAUT else ""))
        return
    choix = [v for v in VARIANTES if v[0] in DEFAUT]
    if args.variantes:
        pref = [x.strip() for x in args.variantes.split(",") if x.strip()]
        choix = [v for v in VARIANTES if any(v[0] == x or v[0].startswith(x) for x in pref)]
    medias = []
    for m in args.medias or MEDIAS_DEFAUT:
        trouves = sorted(glob.glob(os.path.expanduser(m)))
        medias += [x for x in trouves if os.path.getsize(x) > 0]
    if not medias:
        sys.exit("aucun média trouvé")
    if any(v[1] == "cuestar" for v in choix):
        if not os.path.exists(args.exe):
            sys.exit("CueStar introuvable : %s (cargo build --release -p cuestar, ou --exe)" % args.exe)
        if not (os.path.exists(os.path.join(os.path.dirname(args.exe), "libmpv-2.dll"))
                or os.path.exists(os.path.join(args.libmpv, "libmpv-2.dll"))):
            sys.exit("libmpv-2.dll introuvable : indiquer le dossier avec --libmpv")
    presentmon = trouver_presentmon(args.presentmon)
    machine = infos_machine()

    dossier = os.path.join(ICI, "resultats", "%s-%s" % (
        datetime.datetime.now().strftime("%Y%m%d-%H%M"), re.sub(r"[^A-Za-z0-9_-]+", "_", args.nom)))
    os.makedirs(dossier, exist_ok=True)
    total = len(choix) * len(medias) * args.repetitions
    print("%d essais, environ %d min. Ne touchez pas au PC pendant les mesures." % (
        total, total * (args.duree + args.chauffe + 10) / 60 + 1))
    print("Machine : " + " ; ".join(machine))
    print("PresentMon : " + (presentmon or "non trouvé (le mode de présentation ne sera pas relevé)"))
    essais = []
    mesurer(choix, medias, args, dossier, essais, total, presentmon)
    chemin = ecrire_rapport(dossier, essais, args, {v[0]: v[3] for v in choix}, machine, presentmon)
    print("\n" + open(chemin, encoding="utf-8").read())
    print("Rapport : " + chemin)


def mesurer(choix, medias, args, dossier, essais, total, presentmon):
    n = 0
    with open(os.path.join(dossier, "mesures.jsonl"), "w", encoding="utf-8") as mesures:
        for rep in range(args.repetitions):
            for media in medias:
                for nom, genre, reglages, _ in choix:
                    n += 1
                    journal = os.path.join(dossier, "%s-%s-%d.log" % (
                        nom, re.sub(r"[^A-Za-z0-9]+", "_", os.path.basename(media))[:30], rep + 1))
                    print("[%d/%d] %s · %s" % (n, total, nom, os.path.basename(media)), flush=True)
                    if genre == "repos":
                        systeme, lecteur, pm = essai_repos(args, journal, presentmon)
                    elif genre == "externe":
                        systeme, lecteur, pm = essai_externe(media, reglages, args, journal, presentmon)
                    else:
                        systeme, lecteur, pm = essai_cuestar(media, reglages, args, journal, presentmon)
                    e = {"variante": nom, "media": media, "repetition": rep + 1,
                         "systeme": systeme, "lecteur": lecteur, "presentmon": pm}
                    essais.append(e)
                    mesures.write(json.dumps(e, ensure_ascii=False) + "\n")
                    mesures.flush()
                    print("    dwm GPU %s %% · lecteur GPU %s %% · affichées/s %s · vitesse %s · %s%s" % (
                        f(systeme.get("dwm_gpu")), f(systeme.get("app_gpu")),
                        f(lecteur.get("presented_per_s")), f(lecteur.get("speed"), "%.3f"),
                        mode_dominant(pm),
                        (" · " + lecteur["erreur"]) if "erreur" in lecteur else ""), flush=True)
                    time.sleep(3)  # dwm.exe se calme entre deux essais


if __name__ == "__main__":
    main()
