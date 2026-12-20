"""Essai de l'entrée NDI de CueStar Extended sur le vrai moteur.

Lance la source d'essai (`cargo run -p star-ndi --example mire`, qui alterne rouge, vert et bleu
toutes les 3 s), demande au moteur de la lire (`ndi://<source>`) et vérifie que les trois
couleurs passent à l'écran. Utilise le pilote de tools/essai-moteur.

    python tools/essai-extended/essai_ndi_in.py <cuestar-extended> <mire>

Le moteur s'ouvre en plein écran sur l'écran de sortie pendant une douzaine de secondes.
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "essai-moteur"))
import moteur  # noqa: E402

if len(sys.argv) != 3:
    sys.exit(__doc__)
exe, mire = sys.argv[1], sys.argv[2]
p = subprocess.Popen([mire, "essai-ndi-in"], stdout=subprocess.PIPE, text=True)
try:
    source = p.stdout.readline().strip()
    print("source :", source)
    m, _ = moteur.demarrer(exe)
    t = m.envoyer(moteur.charger("ndi://" + source))
    time.sleep(12)
    erreurs = m.erreurs(t)
    vues = {v.id for v in m.vues(t)}
    m.quitter()
finally:
    p.kill()
print("erreurs :", erreurs)
print("couleurs vues :", sorted(vues))
ok = not erreurs and {"rouge", "vert", "bleu"} <= vues
print("OK" if ok else "ÉCHEC")
sys.exit(0 if ok else 1)
