#!/usr/bin/env python3
"""Lit une capture réseau (.pcapng de pktmon ou Wireshark, .pcap de tcpdump) et la rend lisible.

    python decode.py <capture.pcapng> [reperes.txt] [--hex] [--ip <adresse>] [--out capture.txt]

Python 3.8+, aucune dépendance, Windows, macOS et Linux. Pour chaque paquet qui porte des
données : l'heure, le sens (qui parle à qui), et le contenu décodé :

- Yamaha RCP (TCP 49280) : lignes de texte (« set … », « NOTIFY set … », « OK get … ») ;
- OSC (UDP, Midas M32 / Behringer X32 port 10023, DM3…) : adresse, types et valeurs, paquets groupés ;
- Shure (TCP 2202, « < REP … > ») et Sennheiser (UDP 53212, lignes CR) : texte ;
- le reste : texte s'il est lisible, sinon hexadécimal + ASCII (protocoles binaires des éditeurs).

`reperes.txt` (écrit par capture.ps1) : une ligne « <heure UTC ISO> <texte> » par geste ; les
repères sont intercalés à leur heure. À la fin : la liste des adresses / commandes vues, avec
leur nombre et les valeurs prises, pour repérer d'un coup d'œil le paramètre bougé.
"""
import collections
import datetime
import struct
import sys

UTC = datetime.timezone.utc


# ------------------------------------------------------------------ lecture pcap / pcapng

def read_capture(path):
    """Rend (horodatage en secondes UTC, type de liaison, octets) pour chaque paquet."""
    data = open(path, "rb").read()
    magic = data[:4]
    if magic in (b"\xd4\xc3\xb2\xa1", b"\xa1\xb2\xc3\xd4", b"\x4d\x3c\xb2\xa1", b"\xa1\xb2\x3c\x4d"):
        yield from read_pcap(data)
    elif magic == b"\x0a\x0d\x0d\x0a":
        yield from read_pcapng(data)
    else:
        raise SystemExit(f"{path} : ni pcap ni pcapng (un .etl de pktmon se convertit avec « pktmon etl2pcap »)")


def read_pcap(data):
    le = data[:4] in (b"\xd4\xc3\xb2\xa1", b"\x4d\x3c\xb2\xa1")
    nano = data[:4] in (b"\x4d\x3c\xb2\xa1", b"\xa1\xb2\x3c\x4d")
    e = "<" if le else ">"
    link = struct.unpack_from(e + "I", data, 20)[0]
    i = 24
    while i + 16 <= len(data):
        s, frac, incl, _ = struct.unpack_from(e + "IIII", data, i)
        i += 16
        yield s + frac / (1e9 if nano else 1e6), link, data[i:i + incl]
        i += incl


def read_pcapng(data):
    i, e, ifaces = 0, "<", []
    while i + 12 <= len(data):
        btype = struct.unpack_from("<I", data, i)[0]
        if btype == 0x0A0D0D0A:  # section : ordre des octets
            e = "<" if data[i + 8:i + 12] == b"\x4d\x3c\x2b\x1a" else ">"
            ifaces = []
        blen = struct.unpack_from(e + "I", data, i + 4)[0]
        if blen < 12:
            break
        body = data[i + 8:i + blen - 4]
        if btype == 1:  # description d'interface
            link = struct.unpack_from(e + "H", body, 0)[0]
            res = 1e-6
            j = 8
            while j + 4 <= len(body):
                code, ln = struct.unpack_from(e + "HH", body, j)
                if code == 0:
                    break
                if code == 9 and ln >= 1:  # if_tsresol
                    v = body[j + 4]
                    res = 2.0 ** -(v & 0x7F) if v & 0x80 else 10.0 ** -v
                j += 4 + ((ln + 3) & ~3)
            ifaces.append((link, res))
        elif btype == 6:  # paquet amélioré
            iface, hi, lo, cap, _ = struct.unpack_from(e + "IIIII", body, 0)
            link, res = ifaces[iface] if iface < len(ifaces) else (1, 1e-6)
            yield ((hi << 32) | lo) * res, link, body[20:20 + cap]
        elif btype == 3:  # paquet simple
            link, res = ifaces[0] if ifaces else (1, 1e-6)
            yield 0.0, link, body[4:]
        i += blen


def parse_ip(link, pkt):
    """Rend (proto, ip src, port src, ip dst, port dst, seq TCP, données) ou None."""
    if link == 1:  # Ethernet
        if len(pkt) < 14:
            return None
        et, off = struct.unpack_from(">H", pkt, 12)[0], 14
        while et in (0x8100, 0x88A8) and len(pkt) >= off + 4:  # VLAN
            et, off = struct.unpack_from(">H", pkt, off + 2)[0], off + 4
        if et != 0x0800:
            return None
        ip = pkt[off:]
    elif link in (101, 228):  # IP brut
        ip = pkt
    elif link == 0 or link == 108:  # boucle locale BSD / macOS
        ip = pkt[4:]
    elif link == 113:  # Linux cooked
        ip = pkt[16:]
    else:
        return None
    if len(ip) < 20 or ip[0] >> 4 != 4:
        return None
    ihl = (ip[0] & 15) * 4
    total = struct.unpack_from(">H", ip, 2)[0] or len(ip)
    proto = ip[9]
    src, dst = ".".join(map(str, ip[12:16])), ".".join(map(str, ip[16:20]))
    seg = ip[ihl:total]
    if proto == 6 and len(seg) >= 20:
        sp, dp, seq = struct.unpack_from(">HHI", seg, 0)
        doff = (seg[12] >> 4) * 4
        return "TCP", src, sp, dst, dp, seq, seg[doff:]
    if proto == 17 and len(seg) >= 8:
        sp, dp = struct.unpack_from(">HH", seg, 0)
        return "UDP", src, sp, dst, dp, None, seg[8:]
    return None


# ------------------------------------------------------------------ décodage du contenu

def osc_str(b, i):
    j = b.index(b"\0", i)
    return b[i:j].decode("utf-8", "replace"), (j + 4) & ~3


def osc(b):
    """Rend la liste des messages OSC du paquet (adresse, texte des arguments), ou None."""
    try:
        if b.startswith(b"#bundle\0"):
            out, i = [], 16
            while i + 4 <= len(b):
                n = struct.unpack_from(">i", b, i)[0]
                sub = osc(b[i + 4:i + 4 + n])
                if sub is None:
                    return None
                out += sub
                i += 4 + n
            return out
        if not b.startswith(b"/"):
            return None
        addr, i = osc_str(b, 0)
        if i >= len(b):
            return [(addr, "")]
        tags, i = osc_str(b, i)
        if not tags.startswith(","):
            return None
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
                args.append(f"blob[{n}] {b[i + 4:i + 4 + min(n, 48)].hex()}"); i += 4 + ((n + 3) & ~3)
            elif t in "TFNI":
                args.append(t)
            else:
                args.append(f"?{t}")
        return [(addr, f"{tags} " + " ".join(args))]
    except (ValueError, struct.error, IndexError):
        return None


def printable(b):
    if not b:
        return False
    ok = sum(1 for c in b if 32 <= c < 127 or c in (9, 10, 13) or c >= 0xC2)
    return ok / len(b) > 0.95


def hexdump(b, limit=256):
    rows = []
    for k in range(0, min(len(b), limit), 16):
        ch = b[k:k + 16]
        rows.append(f"{k:04x}  {ch.hex(' '):47}  " + "".join(chr(c) if 32 <= c < 127 else "." for c in ch))
    if len(b) > limit:
        rows.append(f"…  ({len(b)} octets en tout)")
    return rows


def text_lines(b):
    t = b.decode("utf-8", "replace").replace("\r\n", "\n").replace("\r", "\n")
    return [x for x in t.split("\n") if x.strip()]


# ------------------------------------------------------------------ regroupement pour le résumé

def key_and_value(line):
    """« set MIXER:Current/InCh/Fader/Level 0 0 -500 » → (« set MIXER:…/Level x=0 y=0 », « -500 »)."""
    w = line.split()
    if not w:
        return None, None
    if w[0] in ("NOTIFY", "OK", "OKm") and len(w) > 1:
        w = w[1:]
    if w[0] in ("set", "get", "setn", "getn", "ssrecall_ex", "sscurrent_ex") and len(w) >= 2:
        return " ".join(w[:4]) if len(w) > 4 else " ".join(w[:2]), " ".join(w[4:]) if len(w) > 4 else ""
    if line.startswith("<") and len(w) >= 4:  # Shure : < REP 1 BATT_BARS 004 >
        return " ".join(w[1:4]), " ".join(w[4:-1])
    return w[0], " ".join(w[1:])


def main():
    args = [a for a in sys.argv[1:]]
    if not args or args[0] in ("-h", "--help"):
        print(__doc__)
        sys.exit(2)
    hexmode = "--hex" in args
    only = None
    if "--ip" in args:
        only = args[args.index("--ip") + 1]
        del args[args.index("--ip"):args.index("--ip") + 2]
    out = None
    if "--out" in args:
        out = args[args.index("--out") + 1]
        del args[args.index("--out"):args.index("--out") + 2]
    args = [a for a in args if a != "--hex"]
    if out:
        sys.stdout = open(out, "w", encoding="utf-8")
    else:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    path = args[0]
    events = []  # (temps, ordre, texte)
    if len(args) > 1:
        for line in open(args[1], encoding="utf-8-sig"):
            line = line.strip()
            if not line:
                continue
            stamp, _, text = line.partition(" ")
            try:
                t = datetime.datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()
            except ValueError:
                continue
            events.append((t, 0, [f"### {text}"]))
    seen_tcp = set()
    summary = collections.OrderedDict()
    count = 0
    for t, link, pkt in read_capture(path):
        p = parse_ip(link, pkt)
        if not p:
            continue
        proto, src, sp, dst, dp, seq, payload = p
        if not payload or (only and only not in (src, dst)):
            continue
        if proto == "TCP":  # retransmissions et doublons (pktmon voit parfois deux fois)
            k = (src, sp, dst, dp, seq, len(payload))
            if k in seen_tcp:
                continue
            seen_tcp.add(k)
        head = f"{proto} {src}:{sp} → {dst}:{dp}"
        lines = []
        msgs = osc(payload) if proto == "UDP" else None
        if msgs is not None:
            for addr, rest in msgs:
                lines.append(f"OSC {addr} {rest}".rstrip())
                summary.setdefault(addr, []).append(rest)
        elif printable(payload) and not hexmode:
            for ln in text_lines(payload):
                lines.append(ln)
                k, v = key_and_value(ln.strip())
                if k:
                    summary.setdefault(k, []).append(v)
        else:
            lines += hexdump(payload)
            summary.setdefault(f"[binaire] {head}", []).append(f"{len(payload)} octets")
        events.append((t, 1, [head] + ["    " + x for x in lines]))
        count += 1
    events.sort(key=lambda e: (e[0], e[1]))
    t0 = events[0][0] if events else 0
    for t, _, lines in events:
        clock = datetime.datetime.fromtimestamp(t).strftime("%H:%M:%S.%f")[:-3] if t else "--:--:--"
        print(f"{clock} +{t - t0:8.3f}  {lines[0]}")
        for x in lines[1:]:
            print(f"{'':24}{x}")
    print(f"\n=== {count} paquets avec des données. Adresses / commandes vues :")
    for k, vals in summary.items():
        distinct = list(dict.fromkeys(v for v in vals if v))
        shown = ", ".join(distinct[:12]) + (" …" if len(distinct) > 12 else "")
        print(f"{len(vals):6}  {k}" + (f"   valeurs : {shown}" if shown else ""))


if __name__ == "__main__":
    main()
