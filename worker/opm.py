"""opm: pustaka kecil yang bisa dipakai skrip adegan episode.

    import opm
    with opm.layer(c, "satelit"):      # nama layer yang terlihat di oputmaze
        satellite(c, ...)
    opm.model3d(c, "3d/bts.sculta", x, y, w, h, az=30, el=20, anim=t - a)   # layer 3D

Kalau skrip dijalankan tanpa oputmaze, layer() tidak melakukan apa-apa dan model3d() menggambar kotak pengganti.
Lisensi: GPL-3.0-or-later.
"""
import os, sys, hashlib, subprocess, contextlib, math

_FAILED = {}


def _tracer():
    w = sys.modules.get("oputmaze_worker") or sys.modules.get("__oputmaze_worker__")
    return getattr(w, "TR", None) if w else None


@contextlib.contextmanager
def layer(c, name):
    tr = _tracer()
    if tr is not None:
        tr.layers.append(str(name))
    try:
        yield
    finally:
        if tr is not None:
            tr.layers.pop()


def exe():
    p = os.environ.get("OPUTMAZE_EXE")
    return p if p and os.path.exists(p) else None


def available():
    return exe() is not None


def root():
    return os.environ.get("OPUTMAZE_ROOT") or os.getcwd()


def _resolve(path):
    if os.path.isabs(path):
        return path
    for base in (root(), os.getcwd()):
        p = os.path.join(base, path)
        if os.path.exists(p):
            return p
    return os.path.join(root(), path)


def render3d(path, w, h, az=30.0, el=20.0, anim=None, fill=0.75, mode="fast", lens=None, bg=None):
    """Render model 3D (.sculta, .bd, .glb) ke PNG lewat oputmaze (pose animasi + Jolteon). Mengembalikan path PNG."""
    src = _resolve(path)
    if not os.path.exists(src):
        raise FileNotFoundError(src)
    w = max(16, int(math.ceil(w / 8.0)) * 8); h = max(16, int(math.ceil(h / 8.0)) * 8)
    st = os.stat(src)
    key = "|".join(str(x) for x in (os.path.abspath(src), st.st_mtime_ns, w, h, round(az, 1), round(el, 1),
                                    None if anim is None else round(anim, 3), fill, mode, lens, bg))
    hsh = hashlib.sha1(key.encode()).hexdigest()[:16]
    cache = os.path.join(root(), ".oputmaze", "cache3d")
    os.makedirs(cache, exist_ok=True)
    out = os.path.join(cache, hsh + ".png")
    if os.path.exists(out):
        return out
    if hsh in _FAILED:
        raise RuntimeError(_FAILED[hsh])
    cmd = [exe(), "render3d", "--in", src, "--out", out, "--res", "%dx%d" % (w, h), "--az", str(az), "--el", str(el),
           "--fill", str(fill), "--mode", mode, "--cache", cache]
    if anim is not None:
        cmd += ["--t", "%.4f" % anim]
    if lens:
        cmd += ["--lens", str(lens)]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0 or not os.path.exists(out):
        _FAILED[hsh] = (r.stderr or r.stdout or "render3d gagal").strip()[-600:]
        raise RuntimeError(_FAILED[hsh])
    return out


def model3d(c, path, x, y, w, h, az=30.0, el=20.0, anim=None, fill=0.75, mode="fast", name=None, a=1.0, lens=None):
    """Gambar model 3D sebagai layer di adegan 2D, berpusat di (x, y) dengan ukuran w x h (koordinat adegan)."""
    import cairo
    if a <= 0 or w <= 1 or h <= 1:
        return
    nm = name or ("3d:" + os.path.basename(path))
    dw, dh = c.user_to_device_distance(w, h)
    pw, ph = min(1536, abs(dw)), min(1536, abs(dh))
    with layer(c, nm):
        try:
            if not available():
                raise RuntimeError("oputmaze tidak tersedia")
            png = render3d(path, pw, ph, az=az, el=el, anim=anim, fill=fill, mode=mode, lens=lens)
            surf = cairo.ImageSurface.create_from_png(png)
            c.save()
            c.translate(x - w / 2, y - h / 2)
            c.scale(w / surf.get_width(), h / surf.get_height())
            c.set_source_surface(surf, 0, 0)
            c.paint_with_alpha(a)
            c.restore()
        except Exception as e:
            c.save()
            c.rectangle(x - w / 2, y - h / 2, w, h)
            c.set_source_rgba(0.5, 0.5, 0.55, 0.35 * a); c.fill()
            c.select_font_face("Sans", 0, 1); c.set_font_size(max(14, w / 14))
            c.set_source_rgba(0.1, 0.1, 0.12, a)
            c.move_to(x - w / 2 + 12, y)
            c.show_text("3D: %s" % os.path.basename(path))
            c.restore()
            sys.stderr.write("opm.model3d: %s\n" % e)
