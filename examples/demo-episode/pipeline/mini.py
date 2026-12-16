"""Pustaka 2D kecil untuk episode contoh oputmaze (netral, tanpa brand).
Konvensi sama dengan pipeline Ngulik: adegan = fungsi sc_xxx(c, t, a), waktu dijangkar ke kata narasi."""
import math

INK = (0.13, 0.14, 0.18); INK2 = (0.36, 0.38, 0.44); WHITE = (1, 1, 1)
SKY = (0.80, 0.90, 0.98); SEA = (0.30, 0.58, 0.82); SEA_D = (0.20, 0.45, 0.70); SAND = (0.97, 0.90, 0.74)
STONE = (0.62, 0.60, 0.58); STONE_D = (0.45, 0.43, 0.42); SUN = (1.0, 0.78, 0.25); CORAL = (0.95, 0.45, 0.38)
TEAL = (0.20, 0.66, 0.62); GRASS = (0.62, 0.80, 0.50); CLOUD = (0.98, 0.98, 1.0); SALT = (0.95, 0.96, 0.98)


def clamp(x, a=0.0, b=1.0):
    return max(a, min(b, x))


def prog(t, a, b):
    return clamp((t - a) / (b - a)) if b > a else (1.0 if t >= a else 0.0)


def out_cubic(k):
    return 1 - (1 - k) ** 3


def in_out(k):
    return k * k * (3 - 2 * k)


def lerp(a, b, k):
    return a + (b - a) * k


def sp(t, at, dur=0.5):
    """muncul dengan sedikit pantulan"""
    k = prog(t, at, at + dur)
    if k <= 0:
        return 0.0
    return 1 + 0.12 * math.sin(k * math.pi) * (1 - k) if k < 1 else 1.0


def fill(c, col, a=1.0):
    c.set_source_rgba(*col, a); c.fill()


def rrect(c, x, y, w, h, r):
    r = min(r, w / 2, h / 2)
    c.new_sub_path()
    c.arc(x + w - r, y + r, r, -math.pi / 2, 0); c.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    c.arc(x + r, y + h - r, r, math.pi / 2, math.pi); c.arc(x + r, y + r, r, math.pi, 1.5 * math.pi)
    c.close_path()


def text(c, s, x, y, size, col=INK, a=1.0, anchor="c", bold=True):
    if a <= 0:
        return
    c.select_font_face("Sans", 0, 1 if bold else 0); c.set_font_size(size)
    xb, yb, w, h, _, _ = c.text_extents(s)
    dx = {"c": -w / 2 - xb, "l": -xb, "r": -w - xb}[anchor]
    c.move_to(x + dx, y - yb - h / 2)
    c.set_source_rgba(*col, a); c.show_text(s)


class Clock:
    """Waktu dari kata narasi: S(i) = awal kalimat i, word(i, tok) = awal kata tok di kalimat i."""

    def __init__(self, words):
        self.words = words
        self.end = words[-1]["e"] + 0.8 if words else 10.0

    def S(self, i):
        return min(w["s"] for w in self.words if w["si"] == i)

    def word(self, i, tok):
        for w in self.words:
            if w["si"] == i and w["w"].strip(".,!?").lower().startswith(tok.lower()):
                return w["s"]
        raise KeyError("kata %r tidak ada di kalimat %d" % (tok, i))


class Cam:
    """Kamera 2D: keys = [(t, zoom, x, y), ...], dilinearkan dengan easing halus."""

    def __init__(self, keys):
        self.keys = sorted(keys)

    def at(self, t):
        ks = self.keys
        if t <= ks[0][0]:
            return ks[0][1:]
        for (t0, *a), (t1, *b) in zip(ks, ks[1:]):
            if t0 <= t <= t1:
                k = in_out(prog(t, t0, t1))
                return tuple(lerp(p, q, k) for p, q in zip(a, b))
        return ks[-1][1:]

    def apply(self, c, t, cx, cy):
        z, x, y = self.at(t)
        c.translate(cx, cy); c.scale(z, z); c.translate(-x, -y)


def sticker(c, t, at, s, x, y, size=44, bg=INK):
    k = sp(t, at, 0.4)
    if k <= 0:
        return
    c.save(); c.translate(x, y); c.scale(k, k)
    c.select_font_face("Sans", 0, 1); c.set_font_size(size)
    w = c.text_extents(s)[2] + 60
    rrect(c, -w / 2, -size * 0.85, w, size * 1.7, size * 0.5); fill(c, bg)
    text(c, s, 0, 0, size, WHITE)
    c.restore()
