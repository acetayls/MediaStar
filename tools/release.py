#!/usr/bin/env python3
"""Synchronize suite versions and validate release tags before packaging."""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
APP_MANIFESTS = {
    "jinglestar": ROOT / "apps/jinglestar/Cargo.toml",
    "cuestar": ROOT / "apps/cuestar/Cargo.toml",
    "oldstar": ROOT / "apps/oldstar/Cargo.toml",
    "mediastar": ROOT / "apps/mediastar/Cargo.toml",
}
COMPANION = ROOT / "companion/mediastar/package.json"
VERSION_RE = re.compile(r"^\d+\.\d+\.\d+$")


def fail(message: str) -> None:
    raise ValueError(message)


def read_version(path: Path) -> str:
    text = path.read_text(encoding="utf-8")
    package = re.search(r"(?ms)^\[package\]\s*(.*?)(?=^\[|\Z)", text)
    version = re.search(r'(?m)^version\s*=\s*"([^"]+)"$', package.group(1)) if package else None
    if version is None:
        fail(f"Impossible de lire la version dans {path.relative_to(ROOT)}")
    return version.group(1)


def write_cargo_version(path: Path, version: str) -> None:
    if read_version(path) == version:
        return
    text = path.read_text(encoding="utf-8")
    updated, count = re.subn(
        r'(?m)^version\s*=\s*"[^"]+"$',
        f'version = "{version}"',
        text,
        count=1,
    )
    if count != 1:
        fail(f"Impossible de trouver le champ version dans {path.relative_to(ROOT)}")
    path.write_text(updated, encoding="utf-8", newline="")


def write_companion_version(version: str) -> None:
    if json.loads(COMPANION.read_text(encoding="utf-8"))["version"] == version:
        return
    text = COMPANION.read_text(encoding="utf-8")
    updated, count = re.subn(
        r'("version"\s*:\s*")[^"]+(")',
        rf"\g<1>{version}\2",
        text,
        count=1,
    )
    if count != 1:
        fail("Impossible de trouver le champ version dans companion/mediastar/package.json")
    COMPANION.write_text(updated, encoding="utf-8", newline="")


def sync_suite(version: str) -> None:
    for path in APP_MANIFESTS.values():
        write_cargo_version(path, version)
    write_companion_version(version)
    subprocess.run(
        ["cargo", "update", "--workspace", "--offline"],
        cwd=ROOT,
        check=True,
    )
    print(f"Versions de la suite synchronisées en {version}; Cargo.lock mis à jour.")


def sync_app(name: str, version: str) -> None:
    if name not in ("jinglestar", "cuestar"):
        fail("Les releases séparées sont disponibles pour jinglestar ou cuestar.")
    write_cargo_version(APP_MANIFESTS[name], version)
    subprocess.run(
        ["cargo", "update", "--workspace", "--offline"],
        cwd=ROOT,
        check=True,
    )
    print(f"Version de {name} synchronisée en {version}; Cargo.lock mis à jour.")


def changelog_has_version(path: Path, version: str) -> bool:
    if not path.is_file():
        return False
    heading = re.compile(rf"^## {re.escape(version)}(?:\s|$)", re.MULTILINE)
    return heading.search(path.read_text(encoding="utf-8")) is not None


def check_release(tag: str) -> None:
    match = re.fullmatch(r"(mediastar|jinglestar|cuestar)-v(\d+\.\d+\.\d+)", tag)
    if not match:
        fail(f"Tag invalide : {tag!r}; format attendu <appli>-vX.Y.Z.")
    app, version = match.groups()

    manifests = APP_MANIFESTS.values() if app == "mediastar" else (APP_MANIFESTS[app],)
    errors = []
    for path in manifests:
        found = read_version(path)
        if found != version:
            errors.append(f"{path.relative_to(ROOT)} vaut {found}, attendu {version}")

    if app == "mediastar":
        companion_version = json.loads(COMPANION.read_text(encoding="utf-8"))["version"]
        if companion_version != version:
            errors.append(f"companion/mediastar/package.json vaut {companion_version}, attendu {version}")
        changelogs = [
            ROOT / "CHANGELOG.md",
            *(ROOT / f"apps/{name}/CHANGELOG.md" for name in APP_MANIFESTS),
        ]
    else:
        changelogs = [ROOT / f"apps/{app}/CHANGELOG.md"]

    for path in changelogs:
        if not changelog_has_version(path, version):
            errors.append(f"entrée {version} manquante dans {path.relative_to(ROOT)}")

    lock_text = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    lock_packages = {}
    for package in re.findall(r"(?ms)^\[\[package\]\]\s*(.*?)(?=^\[\[package\]\]|\Z)", lock_text):
        name = re.search(r'(?m)^name\s*=\s*"([^"]+)"$', package)
        package_version = re.search(r'(?m)^version\s*=\s*"([^"]+)"$', package)
        if name and package_version and name.group(1) in APP_MANIFESTS:
            lock_packages[name.group(1)] = package_version.group(1)
    for name in APP_MANIFESTS if app == "mediastar" else (app,):
        if lock_packages.get(name) != version:
            errors.append(f"Cargo.lock ne contient pas {name} {version}")

    if errors:
        fail("Vérification de release échouée :\n- " + "\n- ".join(errors))
    print(f"Release {tag} : versions, Cargo.lock et changelogs concordent.")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)

    suite = commands.add_parser("sync-suite", help="synchroniser les versions de toute la suite")
    suite.add_argument("version")

    single = commands.add_parser("sync-app", help="synchroniser une application autonome")
    single.add_argument("app", choices=("jinglestar", "cuestar"))
    single.add_argument("version")

    check = commands.add_parser("check", help="valider les manifests avant une release")
    check.add_argument("--tag", required=True)

    args = parser.parse_args()
    try:
        if args.command == "sync-suite":
            if not VERSION_RE.fullmatch(args.version):
                fail("La version doit être au format X.Y.Z.")
            sync_suite(args.version)
        elif args.command == "sync-app":
            if not VERSION_RE.fullmatch(args.version):
                fail("La version doit être au format X.Y.Z.")
            sync_app(args.app, args.version)
        else:
            check_release(args.tag)
    except (OSError, KeyError, json.JSONDecodeError, subprocess.CalledProcessError, ValueError) as error:
        print(f"Erreur : {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
