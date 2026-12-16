"""Episode contoh oputmaze: "Kenapa air laut asin?" (netral, bebas dipakai).
Konvensi Ngulik: adegan = sc_xxx(c, t, a), jangkar waktu Wd(kalimat, "kata"), kamera Cam([(t, zoom, x, y)]).

python demo_2d.py --out frames --words ../audio/words_final.json [--still 1.5 6] [--part k/n]
"""
import os, sys, json, math, argparse
import cairo
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from mini import (Clock, Cam, sticker, text, rrect, fill, prog, sp, out_cubic, in_out, lerp, clamp,
                  INK, INK2, WHITE, SKY, SEA, SEA_D, SAND, STONE, STONE_D, SUN, CORAL, TEAL, GRASS, CLOUD, SALT)
try:
    import opm                    # disediakan oputmaze: layer 3D dan nama layer
except ImportError:
    opm = None

W, H, FPS = 1080, 1920, 30
SX, SY, SW, SH = 40, 300, 1000, 1180
XF = 0.30
WORDS = []
K = None


def S(i):
    return K.S(i)


def Wd(i, tok):
    return K.word(i, tok)


# ---------------- komponen ----------------
def cloud(c, x, y, s=1.0, a=1.0):
    """awan bulat tiga gumpal"""
    if s <= 0:
        return
    c.save(); c.translate(x, y); c.scale(s, s)
    for dx, dy, r in ((-70, 10, 60), (0, -20, 80), (75, 12, 58)):
        c.arc(dx, dy, r, 0, 2 * math.pi); fill(c, CLOUD, a)
    c.rectangle(-120, 10, 240, 60); fill(c, CLOUD, a)
    c.restore()


def drop(c, x, y, s=1.0, col=SEA, a=1.0):
    """tetes air"""
    if s <= 0:
        return
    c.save(); c.translate(x, y); c.scale(s, s)
    c.move_to(0, -34); c.curve_to(20, -6, 22, 10, 22, 16); c.arc(0, 16, 22, 0, math.pi); c.curve_to(-22, 10, -20, -6, 0, -34)
    c.close_path(); fill(c, col, a)
    c.restore()


def rock(c, x, y, s=1.0, minerals=0.0, t=0.0):
    """batu dengan butir mineral yang bisa lepas (minerals 0..1)"""
    if s <= 0:
        return
    c.save(); c.translate(x, y); c.scale(s, s)
    c.move_to(-170, 60); c.line_to(-140, -60); c.line_to(-40, -110); c.line_to(90, -90); c.line_to(170, -10); c.line_to(150, 70)
    c.close_path(); fill(c, STONE)
    c.move_to(-170, 60); c.line_to(150, 70); c.line_to(170, -10); c.line_to(120, 30); c.close_path(); fill(c, STONE_D)
    for i in range(9):
        ang = i * 0.7; rx = 120 * math.cos(ang) * 0.8; ry = 40 * math.sin(ang * 1.3) - 10
        off = minerals * (60 + 20 * i) * (1 if i % 2 else -0.6)
        c.arc(rx + off * 0.4, ry + off, 9, 0, 2 * math.pi); fill(c, SALT if i % 3 else SUN, 1 - 0.3 * minerals)
    c.restore()


def river(c, t, y0=760, k=1.0):
    """sungai berkelok dengan arus yang bergerak"""
    if k <= 0:
        return
    c.move_to(-50, y0); c.curve_to(250, y0 - 120, 500, y0 + 140, 1050, y0 - 40)
    c.line_to(1050, y0 + 80); c.curve_to(500, y0 + 260, 250, y0, -50, y0 + 120); c.close_path(); fill(c, SEA, k)
    for i in range(6):
        ph = (t * 0.35 + i / 6) % 1
        x = lerp(0, 1000, ph); y = y0 + 40 + 60 * math.sin(ph * 6)
        c.arc(x, y, 8, 0, 2 * math.pi); fill(c, SALT, k * 0.9)


def sun(c, x, y, s=1.0, t=0.0):
    """matahari dengan sinar berputar pelan"""
    if s <= 0:
        return
    c.save(); c.translate(x, y); c.scale(s, s); c.rotate(t * 0.3)
    for i in range(10):
        c.save(); c.rotate(i * math.pi / 5); rrect(c, 95, -10, 50, 20, 10); fill(c, SUN); c.restore()
    c.arc(0, 0, 80, 0, 2 * math.pi); fill(c, SUN)
    c.restore()


def sea(c, t, y=820, salt=0.0):
    c.rectangle(-100, y, 1200, 600); fill(c, SEA)
    for i in range(7):
        xx = ((i * 180 + t * 30) % 1300) - 150
        c.arc(xx, y + 50 + (i % 3) * 80, 30, math.pi * 1.1, math.pi * 1.9); c.set_line_width(5); c.set_source_rgba(*WHITE, 0.6); c.stroke()
    for i in range(int(40 * salt)):
        c.arc((i * 131) % 1000, y + 40 + (i * 53) % 300, 6, 0, 2 * math.pi); fill(c, SALT, 0.9)


def salt_crystal(c, t, x, y, size, k=1.0):
    """kristal garam: layer 3D (model Sculta) kalau oputmaze tersedia, kalau tidak kotak 2D"""
    if k <= 0:
        return
    if opm is not None and opm.available():
        opm.model3d(c, "3d/kristal.sculta", x, y, size * k, size * k, az=25 + 40 * t, el=25, name="kristal garam")
    else:
        c.save(); c.translate(x, y); c.rotate(0.3 * t); c.scale(k, k)
        rrect(c, -size / 3, -size / 3, size / 1.5, size / 1.5, 12); fill(c, SALT)
        c.restore()


# ---------------- adegan ----------------
def sc_hujan(c, t, a):                      # 0-1: hujan tawar, laut asin
    c.rectangle(0, 0, SW, SH); fill(c, SKY)
    cam = Cam([(a, 1.1, 500, 520), (Wd(1, "laut"), 1.0, 500, 600)])
    c.save(); cam.apply(c, t, 500, 590)
    sea(c, t, 900)
    cloud(c, 300, 220, sp(t, a + 0.1))
    cloud(c, 700, 180, 0.8 * sp(t, a + 0.3))
    for i in range(10):
        ph = (t * 0.9 + i * 0.137) % 1
        drop(c, 160 + i * 75, lerp(300, 880, ph), 0.6, a=prog(t, Wd(0, "hujan"), Wd(0, "hujan") + 0.3))
    c.restore()
    if t < Wd(1, "Tapi"):
        sticker(c, t, Wd(0, "tawar") - 0.05, "air hujan: tawar", 500, 1060, 46)
    else:
        sticker(c, t, Wd(1, "asin") - 0.05, "air laut: asin", 500, 1060, 46, bg=CORAL)


def sc_batu(c, t, a):                       # 2: hujan melarutkan mineral dari batu
    c.rectangle(0, 0, SW, SH); fill(c, SAND)
    cam = Cam([(a, 1.0, 500, 600), (Wd(2, "mineral"), 1.25, 500, 640)])
    c.save(); cam.apply(c, t, 500, 590)
    rock(c, 500, 640, 1.3 * sp(t, a + 0.05), minerals=prog(t, Wd(2, "melarutkan"), Wd(2, "batu") + 0.4), t=t)
    for i in range(6):
        ph = (t * 1.1 + i / 6) % 1
        drop(c, 330 + i * 70, lerp(150, 520, ph), 0.5, a=0.8)
    c.restore()
    sticker(c, t, Wd(2, "mineral") - 0.05, "mineral larut dari batu", 500, 1060, 44, bg=TEAL)


def sc_sungai(c, t, a):                     # 3: sungai membawa mineral ke laut
    c.rectangle(0, 0, SW, SH); fill(c, GRASS)
    cam = Cam([(a, 1.15, 300, 700), (Wd(3, "laut"), 1.0, 500, 640)])
    c.save(); cam.apply(c, t, 500, 590)
    river(c, t, 700, sp(t, a + 0.05))
    sea(c, t, 980, salt=prog(t, Wd(3, "laut"), Wd(3, "laut") + 1.0) * 0.4)
    c.restore()
    sticker(c, t, Wd(3, "membawa") - 0.05, "sungai bawa mineral ke laut", 500, 1060, 42)


def sc_uap(c, t, a):                        # 4: air menguap, garam tertinggal
    c.rectangle(0, 0, SW, SH); fill(c, SKY)
    cam = Cam([(a, 1.0, 500, 600), (Wd(4, "garamnya"), 1.08, 500, 700)])
    c.save(); cam.apply(c, t, 500, 590)
    sun(c, 800, 200, sp(t, a + 0.05), t=t)
    sea(c, t, 820, salt=0.4 + 0.6 * prog(t, Wd(4, "garamnya"), Wd(4, "tertinggal") + 0.4))
    vk = prog(t, Wd(4, "menguap") - 0.2, Wd(4, "menguap") + 0.6)
    for i in range(7):
        ph = (t * 0.6 + i / 7) % 1
        drop(c, 150 + i * 110, lerp(800, 300, ph), 0.45, col=WHITE, a=vk * (1 - ph))
    c.restore()
    sticker(c, t, Wd(4, "tertinggal") - 0.05, "air pergi, garam tinggal", 500, 1060, 44, bg=CORAL)


def sc_akhir(c, t, a):                      # 5: laut makin asin dari waktu ke waktu
    c.rectangle(0, 0, SW, SH); fill(c, SEA_D)
    cam = Cam([(a, 1.0, 500, 600), (K.end, 1.06, 500, 620)])
    c.save(); cam.apply(c, t, 500, 590)
    salt_crystal(c, t, 500, 520, 520, sp(t, a + 0.1, 0.6))
    text(c, "makin asin", 500, 900, 64, WHITE, a=prog(t, Wd(5, "asin") - 0.2, Wd(5, "asin") + 0.2))
    c.restore()
    sticker(c, t, Wd(5, "waktu") - 0.05, "garam menumpuk ribuan tahun", 500, 1060, 42)


SCENES = [(0, sc_hujan, "wipe"), (2, sc_batu, "wipe"), (3, sc_sungai, "pop"), (4, sc_uap, "wipe"), (5, sc_akhir, "pop")]


def stage(c, fn, t, a):
    c.push_group()
    c.save(); rrect(c, SX, SY, SW, SH, 36); c.clip(); c.translate(SX, SY)
    fn(c, t, a)
    c.restore()
    return c.pop_group()


def caption(c, t):
    cur = [w for w in WORDS if w["si"] == next((x["si"] for x in WORDS if x["s"] - 0.05 <= t <= x["e"] + 0.3), -1)]
    if not cur:
        return
    s = " ".join(w["w"] for w in cur)
    text(c, s, W / 2, 1640, 40, INK)


def draw_frame(t):
    sf = cairo.ImageSurface(cairo.FORMAT_ARGB32, W, H); c = cairo.Context(sf)
    c.set_source_rgb(0.97, 0.95, 0.90); c.paint()
    text(c, "Kenapa air laut asin?", W / 2, 170, 64, INK)
    starts = [S(s) if i else 0.0 for i, (s, _, _) in enumerate(SCENES)]
    idx = max(i for i in range(len(SCENES)) if starts[i] <= t + 1e-6)
    pat = stage(c, SCENES[idx][1], t, starts[idx])
    k = prog(t, starts[idx], starts[idx] + XF) if idx > 0 else 1.0
    if k < 1:
        prev = stage(c, SCENES[idx - 1][1], t, starts[idx - 1])
        c.set_source(prev); c.paint()
        e = in_out(k)
        c.save(); c.rectangle(SX, SY, SW * e, SH); c.clip(); c.set_source(pat); c.paint(); c.restore()
    else:
        c.set_source(pat); c.paint()
    rrect(c, SX, SY, SW, SH, 36); c.set_line_width(6); c.set_source_rgba(*INK); c.stroke()
    caption(c, t)
    buf = sf.get_data()
    return Image.frombuffer("RGBA", (W, H), bytes(buf), "raw", "BGRA", 0, 1).convert("RGB")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True); ap.add_argument("--words", required=True)
    ap.add_argument("--still", type=float, nargs="*"); ap.add_argument("--part", default="0/1")
    ap.add_argument("--end", type=float, default=0)
    A = ap.parse_args()
    WORDS[:] = json.load(open(A.words, encoding="utf-8"))
    K = Clock(WORDS)
    if A.end:
        K.end = A.end
    os.makedirs(A.out, exist_ok=True)
    ts = A.still if A.still else [i / FPS for i in range(int(K.end * FPS))]
    pk, pn = map(int, A.part.split("/"))
    for i, t in enumerate(ts):
        if i % pn != pk:
            continue
        im = draw_frame(t)
        name = ("still_%05.1f.png" % t) if A.still else ("f_%04d.png" % i)
        im.save(os.path.join(A.out, name), compress_level=1)
    print("ok", round(K.end, 1))
