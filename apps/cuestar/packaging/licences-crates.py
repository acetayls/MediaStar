#!/usr/bin/env python3
"""Régénère licences/crates-rust.txt : les bibliothèques Rust compilées dans MediaStar (JingleStar,
CueStar, OldStar et la mise à jour), avec leur licence ET le texte complet de chaque licence
(les licences MIT, Apache, BSD… demandent que leur texte accompagne le programme).
Le même fichier est livré avec chaque paquet (MediaStar, CueStar, JingleStar).

Demande cargo-about (une fois : cargo install cargo-about --locked --features cli).
À lancer après un changement de dépendances :
    python3 apps/cuestar/packaging/licences-crates.py
Réglages (licences acceptées, systèmes visés) : licences-crates/about.toml ; mise en page :
licences-crates/about.hbs.
"""
import pathlib
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent
workspace = here.parents[2]
conf = here / "licences-crates"
out = here / "licences" / "crates-rust.txt"

cmd = [
    "cargo", "about", "generate",
    "--manifest-path", str(workspace / "apps" / "mediastar" / "Cargo.toml"),
    "--config", str(conf / "about.toml"),
    "--locked",
    "--output-file", str(out),
    str(conf / "about.hbs"),
]
try:
    subprocess.run(cmd, check=True)
except FileNotFoundError:
    sys.exit("cargo introuvable")
except subprocess.CalledProcessError:
    sys.exit("cargo-about a échoué (installé ? cargo install cargo-about --locked --features cli ;"
             " licence non acceptée ? voir licences-crates/about.toml)")

text = out.read_text(encoding="utf-8")
n = text.split("=== Textes", 1)[0].count(" : ")
print(f"{out} : {n} bibliothèques")
