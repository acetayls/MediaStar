"""Icône de pptStar au format MediaStar : la grille de tuiles des modules avec, au centre, une
tuile orange PowerPoint portant un écran sur son pied.

    python tools/icones/pptstar_icone.py apps/pptstar/assets

Produit les SVG (logo/) et les PNG, ICO et ICNS (icons/). Dépend de Pillow.
"""
import os
import sys

from PIL import Image, ImageDraw

ORANGE = "#D35230"      # orange PowerPoint
ENCRE = "#202026"       # glyphe, comme la flèche de lecture de CueStar
TUILES = [
    (180.8, 180.8, "#4A8FDB"), (411.2, 180.8, "#4FAE58"), (641.6, 180.8, "#E2B232"),
    (180.8, 411.2, "#E27A30"), (641.6, 411.2, "#9B6BD3"),
    (180.8, 641.6, "#3FB8AF"), (411.2, 641.6, "#D9534F"), (641.6, 641.6, "#8A8A90"),
]
# Glyphe dans un repère 100 × 100 : écran, pied, socle et un petit graphique.
BARRES = [(27, 41, 10, 15), (45, 32, 10, 24), (63, 37, 10, 19)]


def svg(petite):
    t = []
    for x, y, c in TUILES:
        t.append(f'<rect x="{x:.2f}" y="{y:.2f}" width="201.6" height="201.6" rx="32.4" fill="#2C2C33"/>')
        t.append(f'<path d="M{x:.2f} {y + 36:.2f}V{y + 32.4:.2f}A32.4 32.4 0 0 1 {x + 32.4:.2f} {y:.2f}H{x + 169.2:.2f}'
                 f'A32.4 32.4 0 0 1 {x + 201.6:.2f} {y + 32.4:.2f}V{y + 36:.2f}Z" fill="{c}"/>')
    t.append('<rect x="315.0" y="315.0" width="394" height="394" rx="79.5" fill="#1E1E23"/>')
    t.append(f'<rect x="337.0" y="337.0" width="350" height="350" rx="59.5" fill="{ORANGE}"/>')
    g = [f'<rect x="12" y="15" width="76" height="50" rx="8" fill="none" stroke="{ENCRE}" stroke-width="9"/>',
         f'<path d="M50 65V80M31 84H69" stroke="{ENCRE}" stroke-width="9" stroke-linecap="round" fill="none"/>']
    g += [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="2.5" fill="{ENCRE}"/>' for x, y, w, h in BARRES]
    t.append('<g transform="translate(372.00 372.00) scale(2.8000)">' + "".join(g) + '</g>')
    corps = "".join(t)
    if petite:
        corps = f'<g transform="translate(512 512) scale(1.28) translate(-512 -512)">{corps}</g>'
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024"><defs>'
            '<linearGradient id="g" x1="0" y1="0" x2="0.35" y2="1"><stop offset="0" stop-color="#2D2D34"/>'
            '<stop offset="1" stop-color="#16161A"/></linearGradient></defs>'
            '<rect width="1024" height="1024" rx="230" fill="url(#g)"/>'
            '<rect x="2" y="2" width="1020" height="1020" rx="228" fill="none" stroke="#FFFFFF" stroke-opacity=".07" stroke-width="4"/>'
            + corps + '</svg>')


def hexa(c, a=255):
    return tuple(int(c[i:i + 2], 16) for i in (1, 3, 5)) + (a,)


def raster(petite, taille=1024, ss=3):
    """Même dessin que le SVG, sur-échantillonné puis réduit."""
    n = taille * ss
    k = n / 1024.0
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    # Fond : dégradé en diagonale, découpé en carré arrondi.
    grad = Image.new("RGBA", (n, n))
    px = grad.load()
    top, bot = hexa("#2D2D34"), hexa("#16161A")
    for y in range(n):
        for x in range(0, n):
            t = max(0.0, min(1.0, (y / n + 0.35 * x / n * 0.35) / (1 + 0.35 * 0.35)))
            px[x, y] = tuple(round(top[i] + (bot[i] - top[i]) * t) for i in range(3)) + (255,)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, n - 1, n - 1), radius=230 * k, fill=255)
    im.paste(grad, (0, 0), mask)
    d = ImageDraw.Draw(im, "RGBA")
    d.rounded_rectangle((2 * k, 2 * k, 1022 * k, 1022 * k), radius=228 * k, outline=(255, 255, 255, 18), width=max(1, round(4 * k)))
    # Contenu : éventuellement agrandi autour du centre.
    s, o = (1.28, 512 - 512 * 1.28) if petite else (1.0, 0.0)

    def P(v):
        return (v * s + o) * k

    def rr(x0, y0, x1, y1, r, fill):
        d.rounded_rectangle((P(x0), P(y0), P(x1), P(y1)), radius=r * s * k, fill=fill)

    for x, y, c in TUILES:
        rr(x, y, x + 201.6, y + 201.6, 32.4, hexa("#2C2C33"))
        # Liseré coloré en haut : le haut de la tuile sur 36 unités.
        band = Image.new("L", (n, n), 0)
        ImageDraw.Draw(band).rounded_rectangle((P(x), P(y), P(x + 201.6), P(y + 201.6)), radius=32.4 * s * k, fill=255)
        cut = Image.new("L", (n, n), 0)
        ImageDraw.Draw(cut).rectangle((0, 0, n, P(y + 36)), fill=255)
        from PIL import ImageChops
        m = ImageChops.multiply(band, cut)
        im.paste(Image.new("RGBA", (n, n), hexa(c)), (0, 0), m)
    d = ImageDraw.Draw(im, "RGBA")
    rr(315, 315, 709, 709, 79.5, hexa("#1E1E23"))
    rr(337, 337, 687, 687, 59.5, hexa(ORANGE))
    # Glyphe : repère 100 × 100 posé en (372, 372) à l'échelle 2,8.
    g = 2.8
    def G(v, base):
        return P(base + v * g)
    enc = hexa(ENCRE)
    w = 9 * g * s * k
    d.rounded_rectangle((G(12, 372) - w / 2 + w / 2, G(15, 372), G(88, 372), G(65, 372)), radius=8 * g * s * k, outline=enc, width=round(w))
    for (x0, y0, x1, y1) in [(50, 65, 50, 80), (31, 84, 69, 84)]:
        d.line((G(x0, 372), G(y0, 372), G(x1, 372), G(y1, 372)), fill=enc, width=round(w))
        for (cx, cy) in [(x0, y0), (x1, y1)]:
            r = w / 2
            d.ellipse((G(cx, 372) - r, G(cy, 372) - r, G(cx, 372) + r, G(cy, 372) + r), fill=enc)
    for x, y, bw, bh in BARRES:
        d.rounded_rectangle((G(x, 372), G(y, 372), G(x + bw, 372), G(y + bh, 372)), radius=2.5 * g * s * k, fill=enc)
    return im.resize((taille, taille), Image.LANCZOS)


def main(dossier):
    logo = os.path.join(dossier, "logo")
    icones = os.path.join(dossier, "icons")
    os.makedirs(logo, exist_ok=True)
    os.makedirs(icones, exist_ok=True)
    for nom, petite in (("pptstar-icone-app.svg", False), ("pptstar-icone-petite.svg", True)):
        with open(os.path.join(logo, nom), "w", encoding="utf-8") as f:
            f.write(svg(petite))
    app = raster(False, 1024)
    app.save(os.path.join(icones, "pptstar-1024.png"))
    app.resize((256, 256), Image.LANCZOS).save(os.path.join(icones, "pptstar-256.png"))
    raster(True, 256).save(os.path.join(icones, "pptstar-fenetre-256.png"))
    tailles = [16, 24, 32, 48, 64, 128, 256]
    app.save(os.path.join(icones, "pptstar.ico"), sizes=[(t, t) for t in tailles])
    app.save(os.path.join(icones, "pptstar.icns"))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
