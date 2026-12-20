"""Essai des couches d'habillage de CueStar Extended sur le vrai moteur.

Affiche une image rouge, pose par-dessus une couche « public » verte (PNG), puis une couche
« retour » bleue qui ne doit PAS apparaître sur le public, masque la verte, et vérifie à chaque
étape la couleur lue sur le retour image du moteur (ce que voit le public).

    python tools/essai-extended/essai_couches.py <cuestar-extended>

Le moteur s'ouvre en plein écran sur l'écran de sortie pendant une dizaine de secondes.
"""
import os
import struct
import sys
import tempfile
import time
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "essai-moteur"))
import moteur  # noqa: E402


def png(chemin, rgb, w=64, h=36):
    brut = b"".join(b"\x00" + bytes(rgb) * w for _ in range(h))

    def morceau(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    with open(chemin, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + morceau(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + morceau(b"IDAT", zlib.compress(brut)) + morceau(b"IEND", b""))


if len(sys.argv) != 2:
    sys.exit(__doc__)
dossier = tempfile.mkdtemp(prefix="essai-couches-")
fond, vert, bleu = (os.path.join(dossier, n) for n in ("fond.png", "vert.png", "bleu.png"))
png(fond, (255, 0, 0))
png(vert, (0, 255, 0))
png(bleu, (0, 0, 255))


def couche(nom, chemin, dest):
    # Cadre dans le coin en haut à gauche : le point lu par le pilote (5 %, 10 %) est dedans.
    return {"name": nom, "kind": {"Image": {"path": chemin}}, "dest": dest, "rect": [0.0, 0.0, 0.3, 0.3],
            "opacity": 1.0, "fade": 0.0, "shown": False}


projet = {"layers": [couche("public", vert, "Public"), couche("retour", bleu, "Return")], "timers": []}
m, _ = moteur.demarrer(sys.argv[1])
echecs = []


def attendre_couleur(attendue, etape, delai=4.0):
    fin = time.time() + delai
    vu = None
    while time.time() < fin:
        v = m.derniere()
        vu = v and v.id
        if vu == attendue:
            print("  ok :", etape, "->", vu)
            return
        time.sleep(0.1)
    print("  ÉCHEC :", etape, "attendu", attendue, "vu", vu)
    echecs.append(etape)


try:
    m.envoyer(moteur.charger(fond))
    attendre_couleur("rouge", "image de fond")
    m.envoyer({"Layers": {"Setup": projet}})
    time.sleep(0.5)
    attendre_couleur("rouge", "couches définies mais pas posées")
    m.envoyer({"Layers": {"Show": {"layer": 0, "fade": 0.0}}})
    attendre_couleur("vert", "couche publique posée par-dessus")
    m.envoyer({"Layers": {"Show": {"layer": 1, "fade": 0.0}}})
    time.sleep(0.5)
    attendre_couleur("vert", "couche retour posée : invisible du public")
    m.envoyer({"Layers": {"Hide": {"layer": 0, "fade": 0.0}}})
    attendre_couleur("rouge", "couche publique masquée")
    print("erreurs du moteur :", m.erreurs(0))
finally:
    m.quitter()
print("ÉCHEC" if echecs else "OK")
sys.exit(1 if echecs else 0)
