#!/usr/bin/env python3
"""Écoute d'une console pour décoder ses paramètres (rétro-ingénierie OldStar).

Ne fait que LIRE : aucune commande « set » n'est jamais envoyée. Python 3.8+, aucune dépendance.

    python ecoute.py yamaha <IP> <fichier.txt> [--inventaire]   # TCP 49280 (CL, QL, DM3, TF, Rivage…)
    python ecoute.py m32    <IP> <fichier.txt>                  # UDP 10023 (Midas M32, Behringer X32)

Tout ce que la console envoie est écrit, horodaté, dans <fichier.txt>. Pendant l'écoute, taper
une phrase puis Entrée (« fader voie 1 à 0 dB ») l'écrit dans le fichier comme repère : c'est ce
qui permet ensuite de relier chaque message à un geste. Ctrl+C arrête.

Yamaha : demande d'abord le modèle et la version (devinfo) ; avec --inventaire, essaie aussi de
lire la liste des paramètres (prminfo / mtrinfo n, jusqu'à la première erreur). Puis écoute les
« NOTIFY » que la console envoie à chaque changement fait en façade ou par un éditeur.
M32 : envoie /info, /status puis /xremote toutes les 8 s, et décode chaque message OSC reçu.
"""
import socket
import struct
import sys
import threading
import time

T0 = time.time()
LOCK = threading.Lock()


def log(out, text):
    line = f"{time.time() - T0:10.3f}  {text}"
    with LOCK:
        out.write(line + "\n")
        out.flush()
    print(line)


def markers(out):
    """Repères tapés au clavier pendant l'écoute."""
    for line in sys.stdin:
        line = line.strip()
        if line:
            log(out, f"### {line}")


# ---------------------------------------------------------------- Yamaha (RCP, texte sur TCP)

def yamaha(ip, out, inventory):
    s = socket.create_connection((ip, 49280), timeout=5)
    f = s.makefile("r", encoding="utf-8", errors="replace", newline="\n")

    def ask(cmd):
        s.sendall((cmd + "\n").encode())
        log(out, f">>> {cmd}")
        while True:  # sauter les NOTIFY arrivés entre-temps, garder la réponse à la commande
            try:
                rep = f.readline()
            except socket.timeout:
                log(out, "<<< (pas de réponse)")
                return None
            if not rep:
                raise ConnectionError("console déconnectée")
            rep = rep.rstrip("\r\n")
            log(out, f"<<< {rep}")
            if not rep.startswith("NOTIFY"):
                return rep

    for what in ("productname", "version", "serialno", "devicename"):
        ask(f"devinfo {what}")
    if inventory:
        for cmd in ("prminfo", "mtrinfo"):
            for i in range(20000):
                rep = ask(f"{cmd} {i}")
                if rep is None or not rep.startswith("OK"):
                    break
                time.sleep(0.01)  # ménager la console
    s.settimeout(None)
    log(out, "--- écoute (bouger les commandes, taper un repère + Entrée)")
    threading.Thread(target=markers, args=(out,), daemon=True).start()
    for rep in f:
        log(out, f"<<< {rep.rstrip()}")
    log(out, "--- console déconnectée")


# ---------------------------------------------------------------- Midas M32 / X32 (OSC sur UDP)

def osc_str(b, i):
    j = b.index(b"\0", i)
    return b[i:j].decode("utf-8", "replace"), (j + 4) & ~3


def osc_msg(addr, *args):
    def pad(x):
        return x + b"\0" * (4 - len(x) % 4)
    tags, data = ",", b""
    for a in args:
        if isinstance(a, int):
            tags, data = tags + "i", data + struct.pack(">i", a)
        else:
            tags, data = tags + "s", data + pad(a.encode())
    return pad(addr.encode()) + pad(tags.encode()) + data


def osc_decode(b):
    try:
        addr, i = osc_str(b, 0)
        if i >= len(b):
            return addr
        tags, i = osc_str(b, i)
        args = []
        for t in tags[1:]:
            if t == "i":
                args.append(str(struct.unpack_from(">i", b, i)[0])); i += 4
            elif t == "f":
                args.append(f"{struct.unpack_from('>f', b, i)[0]:.6g}"); i += 4
            elif t == "s":
                v, i = osc_str(b, i); args.append(repr(v))
            elif t == "b":
                n = struct.unpack_from(">i", b, i)[0]
                args.append(f"blob[{n}] {b[i + 4:i + 4 + min(n, 64)].hex()}"); i += 4 + ((n + 3) & ~3)
            else:
                args.append(f"?{t}")
        return f"{addr} {tags} " + " ".join(args)
    except Exception:  # message non OSC : le garder brut
        return "brut " + b.hex()


def m32(ip, out):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("", 0))
    s.settimeout(0.5)
    dst = (ip, 10023)
    for a in ("/info", "/status"):
        s.sendto(osc_msg(a), dst)
        log(out, f">>> {a}")
    log(out, "--- écoute (bouger les commandes, taper un repère + Entrée)")
    threading.Thread(target=markers, args=(out,), daemon=True).start()
    last = 0.0
    while True:
        if time.time() - last > 8:
            s.sendto(osc_msg("/xremote"), dst)
            last = time.time()
        try:
            b, _ = s.recvfrom(65536)
        except socket.timeout:
            continue
        log(out, f"<<< {osc_decode(b)}")


def main():
    if len(sys.argv) < 4 or sys.argv[1] not in ("yamaha", "m32"):
        print(__doc__)
        sys.exit(2)
    kind, ip, path = sys.argv[1:4]
    with open(path, "a", encoding="utf-8") as out:
        log(out, f"=== {kind} {ip} {time.strftime('%Y-%m-%d %H:%M:%S')}")
        try:
            if kind == "yamaha":
                yamaha(ip, out, "--inventaire" in sys.argv)
            else:
                m32(ip, out)
        except KeyboardInterrupt:
            log(out, "=== arrêt")


if __name__ == "__main__":
    main()
