"""oputmaze worker: menjalankan skrip adegan pycairo milik episode, menangkap frame,
dan mencatat setiap operasi gambar (fill/stroke/text/paint) beserta baris kode pemanggilnya.

Protokol: satu objek JSON per baris di stdin, satu balasan JSON per baris di stdout.
Lisensi: GPL-3.0-or-later (bagian dari oputmaze).
"""
import sys, os, json, runpy, traceback, inspect, linecache, tempfile, time, math, io, contextlib

PROTO = sys.stdout
sys.stdout = sys.stderr          # cetakan skrip episode tidak boleh merusak protokol
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

sys.modules.setdefault("oputmaze_worker", sys.modules[__name__])
import cairo
from PIL import Image

_ORIG_SAVE = Image.Image.save
CAPTURE = {"on": False, "img": None}


def _patched_save(self, fp, *a, **k):
    if CAPTURE["on"]:
        CAPTURE["img"] = self.copy()
        return None
    return _ORIG_SAVE(self, fp, *a, **k)


Image.Image.save = _patched_save

STATE = {
    "script": None, "words": None, "args": None, "root": None, "paths": [],
    "tmp": tempfile.mkdtemp(prefix="oputmaze_"), "n": 0, "g": None, "info": None,
}
EXCL = set()
for p in {sys.prefix, sys.base_prefix, sys.exec_prefix, os.path.dirname(os.__file__)}:
    if p:
        EXCL.add(os.path.normcase(os.path.abspath(p)))
EXCL.add(os.path.normcase(HERE))
_user_cache = {}


def is_user_file(fn):
    r = _user_cache.get(fn)
    if r is not None:
        return r
    if not fn or fn.startswith("<"):
        r = False
    else:
        a = os.path.normcase(os.path.abspath(fn))
        r = not any(a.startswith(e + os.sep) or a == e for e in EXCL) and "site-packages" not in a and "dist-packages" not in a
        if os.path.basename(a) == "opm.py":
            r = False
    _user_cache[fn] = r
    return r


# ---------------------------------------------------------------- tracing context
class Tracer:
    def __init__(self):
        self.reset(False, None)

    def reset(self, on, pick=None):
        self.on = on
        self.pick = pick            # (px, py) device, atau None
        self.ops = []               # (kind, bbox, stack_id, hit, layer)
        self.stacks = []
        self.stack_ix = {}
        self.layers = []            # opm.layer(...)


TR = Tracer()
GROUP_IDS = set()


def _stack():
    f = sys._getframe(3)
    out = []
    while f is not None and len(out) < 14:
        co = f.f_code
        if is_user_file(co.co_filename):
            out.append((co.co_filename, f.f_lineno, co.co_name, co.co_firstlineno))
        f = f.f_back
    key = tuple(out)
    ix = TR.stack_ix.get(key)
    if ix is None:
        ix = len(TR.stacks)
        TR.stacks.append(key)
        TR.stack_ix[key] = ix
    return ix


def _dev_bbox(ctx, x0, y0, x1, y1):
    pts = [ctx.user_to_device(x, y) for x, y in ((x0, y0), (x1, y0), (x0, y1), (x1, y1))]
    xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
    return [min(xs), min(ys), max(xs), max(ys)]


def _clip_bbox(ctx, bb):
    try:
        cb = _dev_bbox(ctx, *ctx.clip_extents())
        bb = [max(bb[0], cb[0]), max(bb[1], cb[1]), min(bb[2], cb[2]), min(bb[3], cb[3])]
    except Exception:
        pass
    return bb


class TraceContext(cairo.Context):
    _alpha = 1.0
    _src = "color"

    # sumber warna
    def set_source_rgba(self, r, g, b, a=1.0):
        self._alpha = a; self._src = "color"
        return super().set_source_rgba(r, g, b, a)

    def set_source_rgb(self, r, g, b):
        self._alpha = 1.0; self._src = "color"
        return super().set_source_rgb(r, g, b)

    def set_source(self, src):
        self._alpha = 1.0
        self._src = "group" if id(src) in GROUP_IDS else ("image" if isinstance(src, cairo.SurfacePattern) else "pattern")
        return super().set_source(src)

    def set_source_surface(self, surf, x=0.0, y=0.0):
        self._alpha = 1.0; self._src = "image"
        return super().set_source_surface(surf, x, y)

    def pop_group(self):
        p = super().pop_group()
        GROUP_IDS.add(id(p))
        return p

    # operasi gambar
    def _rec(self, kind, extents_fn, hit_fn, alpha=None):
        if not TR.on:
            return
        try:
            a = self._alpha if alpha is None else alpha
            if a <= 0.02:
                return
            bb = _clip_bbox(self, _dev_bbox(self, *extents_fn()))
            if bb[2] - bb[0] < 0.5 or bb[3] - bb[1] < 0.5:
                return
            hit = False
            if TR.pick is not None:
                px, py = TR.pick
                if bb[0] <= px <= bb[2] and bb[1] <= py <= bb[3]:
                    ux, uy = self.device_to_user(px, py)
                    try:
                        hit = bool(hit_fn(ux, uy))
                    except Exception:
                        hit = True
                    if hit:
                        try:
                            hit = bool(self.in_clip(ux, uy))
                        except Exception:
                            pass
            src = self._src
            k = kind if src in ("color", "pattern") else (kind + ":" + src)
            TR.ops.append((k, [round(v, 1) for v in bb], _stack(), hit, "/".join(TR.layers)))
        except Exception:
            pass

    def fill(self):
        self._rec("fill", self.fill_extents, self.in_fill)
        return super().fill()

    def fill_preserve(self):
        self._rec("fill", self.fill_extents, self.in_fill)
        return super().fill_preserve()

    def stroke(self):
        self._rec("stroke", self.stroke_extents, self.in_stroke)
        return super().stroke()

    def stroke_preserve(self):
        self._rec("stroke", self.stroke_extents, self.in_stroke)
        return super().stroke_preserve()

    def paint(self):
        self._rec("paint", self.clip_extents, lambda x, y: True)
        return super().paint()

    def paint_with_alpha(self, a):
        self._rec("paint", self.clip_extents, lambda x, y: True, alpha=a * self._alpha)
        return super().paint_with_alpha(a)

    def mask(self, pattern):
        self._rec("mask", self.clip_extents, lambda x, y: True)
        return super().mask(pattern)

    def mask_surface(self, surface, x=0.0, y=0.0):
        self._rec("mask", self.clip_extents, lambda x, y: True)
        return super().mask_surface(surface, x, y)

    def show_text(self, txt):
        if TR.on:
            try:
                cx, cy = self.get_current_point()
                xb, yb, w, h, _, _ = self.text_extents(txt)
                ex = (cx + xb, cy + yb, cx + xb + w, cy + yb + h)
                self._rec("text", lambda: ex, lambda x, y: ex[0] <= x <= ex[2] and ex[1] <= y <= ex[3])
            except Exception:
                pass
        return super().show_text(txt)


cairo.Context = TraceContext


@contextlib.contextmanager
def layer(name):
    TR.layers.append(str(name))
    try:
        yield
    finally:
        TR.layers.pop()


# ---------------------------------------------------------------- menjalankan skrip
def purge_user_modules():
    for name, m in list(sys.modules.items()):
        f = getattr(m, "__file__", None)
        if f and is_user_file(f) and name != "__main__":
            del sys.modules[name]
    linecache.clearcache()
    _user_cache.clear()


def build_argv(t):
    out = []
    for a in STATE["args"]:
        a = a.replace("{tmp}", STATE["tmp"]).replace("{words}", STATE["words"] or "")
        if a == "{t}":
            out.append("%.4f" % t)
        else:
            out.append(a)
    return [STATE["script"]] + out


def run_still(t, trace=False, pick=None):
    GROUP_IDS.clear()
    TR.reset(trace or pick is not None, pick)
    CAPTURE["on"] = True; CAPTURE["img"] = None
    old_argv, old_cwd = sys.argv, os.getcwd()
    sys.argv = build_argv(t)
    os.chdir(os.path.dirname(STATE["script"]))
    try:
        g = runpy.run_path(STATE["script"], run_name="__main__")
    finally:
        sys.argv = old_argv
        os.chdir(old_cwd)
        CAPTURE["on"] = False
        TR.on = False
    # run_path mengembalikan salinan; pakai dict globals asli milik fungsi skrip
    for v in g.values():
        if inspect.isfunction(v) and os.path.abspath(v.__code__.co_filename) == STATE["script"]:
            g = v.__globals__
            break
    STATE["g"] = g
    return g, CAPTURE["img"]


def save_png(img, tag="still"):
    STATE["n"] += 1
    p = os.path.join(STATE["tmp"], "%s_%06d.png" % (tag, STATE["n"]))
    _ORIG_SAVE(img, p, compress_level=1)
    return p


def rel(p):
    try:
        r = os.path.relpath(p, STATE["root"])
        return r.replace("\\", "/") if not r.startswith("..") else p.replace("\\", "/")
    except ValueError:
        return p.replace("\\", "/")


def src_line(f, ln):
    return linecache.getline(f, ln).strip()[:240]


PRIMS = {"fill", "ln", "rrect", "ellipse", "text", "tw", "stroke", "circle", "rect", "poly", "line", "path",
         "rounded", "shadow", "arrow", "fill_rgb", "draw_text", "_text", "set_col", "col", "stage_group",
         "draw_frame", "frame", "<module>", "dotgrid", "bg"}


def scene_names():
    info = STATE.get("info") or {}
    return {s["fn"] for s in info.get("scenes", [])}


def describe_stack(ix):
    frames = TR.stacks[ix]
    scenes = scene_names()
    fr = [{"file": rel(f), "abs": f, "line": ln, "func": fn, "def_line": dl, "code": src_line(f, ln)} for (f, ln, fn, dl) in frames]
    scene = next((x for x in fr if x["func"] in scenes), None)
    comp = None
    for x in fr:
        if x["func"] in scenes:
            break
        if x["func"] in PRIMS or x["func"].startswith("_"):
            continue
        comp = x
        break
    callsite = None
    if comp is not None:
        # baris di lapisan atas yang memanggil komponen
        i = fr.index(comp)
        callsite = fr[i + 1] if i + 1 < len(fr) else None
    elif scene is not None:
        callsite = scene
    return {"frames": fr, "scene": scene["func"] if scene else None, "component": comp["func"] if comp else None,
            "component_def": ({"file": comp["file"], "line": comp["def_line"]} if comp else None),
            "callsite": ({"file": callsite["file"], "line": callsite["line"], "code": callsite["code"], "func": callsite["func"]} if callsite else None)}


def label_for(d, kind):
    if d["component"]:
        return "%s()" % d["component"]
    if d["callsite"]:
        c = d["callsite"]["code"]
        return (c[:40] + "...") if len(c) > 43 else c
    return kind


# ---------------------------------------------------------------- info dan probe
def get_info(g, img):
    W = g.get("W") or (img.size[0] if img else 1080)
    H = g.get("H") or (img.size[1] if img else 1920)
    fps = g.get("FPS") or 30
    words = g.get("WORDS") or g.get("words") or []
    K = g.get("K")
    words_out = []
    for w in words:
        if isinstance(w, dict) and "s" in w:
            words_out.append({"w": str(w.get("w", "")), "s": float(w["s"]), "e": float(w.get("e", w["s"])), "si": w.get("si")})
    end = None
    for cand in (getattr(K, "end", None), g.get("end"), g.get("END")):
        if isinstance(cand, (int, float)) and cand > 0:
            end = float(cand); break
    if end is None:
        end = (words_out[-1]["e"] + 0.5) if words_out else 10.0
    scenes = []
    for i, sc in enumerate(g.get("SCENES") or []):
        items = sc if isinstance(sc, (list, tuple)) else (sc,)
        fn = next((x for x in items if callable(x)), None)
        si = next((x for x in items if isinstance(x, int)), None)
        tr = next((x for x in items if isinstance(x, str)), None)
        if fn is None:
            continue
        start = 0.0
        if i > 0 and si is not None and K is not None:
            try:
                start = float(K.S(si)) if hasattr(K, "S") else float(K.start[si])
            except Exception:
                start = 0.0
        try:
            lines, ln = inspect.getsourcelines(fn)
            first = lines[0]
            note = first.split("#", 1)[1].strip() if "#" in first else (inspect.getdoc(fn) or "")
            f = inspect.getsourcefile(fn)
        except Exception:
            ln, note, f = 0, "", STATE["script"]
        scenes.append({"fn": fn.__name__, "si": si, "transition": tr, "start": start, "note": note[:200], "file": rel(f), "line": ln})
    for i, s in enumerate(scenes):
        s["end"] = scenes[i + 1]["start"] if i + 1 < len(scenes) else end
    return {"w": W, "h": H, "fps": fps, "end": end, "words": words_out, "scenes": scenes,
            "script": rel(STATE["script"]), "root": STATE["root"]}


OVERLAY_NAMES = ("sticker", "source_tag", "chip_label", "title_q", "host_bust", "big_num", "caption", "badge", "label")


def probe(step=0.2):
    g = STATE["g"]; info = STATE["info"]
    if g is None or info is None:
        raise RuntimeError("belum load")
    cams, overlays = {}, {}
    cur = {"t": 0.0, "scene": None}

    def site():
        f = sys._getframe(2)
        while f is not None and not is_user_file(f.f_code.co_filename):
            f = f.f_back
        return (f.f_code.co_filename, f.f_lineno, f.f_code.co_name) if f else ("?", 0, "?")

    patched = []

    def patch(owner, name, new, is_dict=False):
        old = owner[name] if is_dict else getattr(owner, name)
        patched.append((owner, name, old, is_dict))
        if is_dict:
            owner[name] = new
        else:
            setattr(owner, name, new)
        return old

    def mk_cam(Cls):
        class PCam(Cls):
            def __init__(self, keys, *a, **k):
                f, ln, fn = site()
                e = cams.setdefault((f, ln), {"file": rel(f), "line": ln, "scene": cur["scene"], "keys": []})
                try:
                    ks = [[round(float(v), 3) for v in kk[:4]] for kk in keys]
                    if ks not in e["keys"]:
                        e["keys"].append(ks)
                except Exception:
                    pass
                super().__init__(keys, *a, **k)
        PCam.__name__ = Cls.__name__
        return PCam

    def mk_ov(nm):
        def wrap(*a, **k):
            f, ln, fn = site()
            e = overlays.setdefault((f, ln), {"file": rel(f), "line": ln, "kind": nm, "scene": cur["scene"], "text": None, "times": []})
            if e["text"] is None:
                e["text"] = next((x for x in a if isinstance(x, str)), None)
            if nm == "sticker" and len(a) > 2 and isinstance(a[2], (int, float)):
                e["at"] = round(float(a[2]), 3)
            e["times"].append(round(cur["t"], 3))
            return None
        return wrap

    spaces = [m for m in list(sys.modules.values()) if getattr(m, "__file__", None) and is_user_file(m.__file__)]
    try:
        for ns in spaces + [g]:
            isd = isinstance(ns, dict)
            get = (lambda n: ns.get(n)) if isd else (lambda n: getattr(ns, n, None))
            Cam = get("Cam")
            if isinstance(Cam, type) and not getattr(Cam, "_opm_probe", False):
                pc = mk_cam(Cam); pc._opm_probe = True
                patch(ns, "Cam", pc, isd)
            for nm in OVERLAY_NAMES:
                fnc = get(nm)
                if callable(fnc) and not isinstance(fnc, type):
                    patch(ns, nm, mk_ov(nm), isd)
        surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, 54, 96)
        for s in info["scenes"]:
            fn = g.get(s["fn"])
            if fn is None:
                continue
            cur["scene"] = s["fn"]
            t = s["start"]
            while t < s["end"] + 1e-6:
                cur["t"] = t
                c = cairo.Context(surf); c.scale(0.05, 0.05)
                try:
                    fn(c, t, s["start"])
                except Exception:
                    pass
                t += step
    finally:
        for owner, name, old, is_dict in reversed(patched):
            if is_dict:
                owner[name] = old
            else:
                setattr(owner, name, old)
    # rapikan rentang waktu overlay
    ov = []
    for (k, e) in overlays.items():
        if not e or not e.get("times"):
            continue
        ts = sorted(set(e["times"]))
        spans, a, b = [], ts[0], ts[0]
        for x in ts[1:]:
            if x - b > step * 1.6:
                spans.append([a, b + step]); a = x
            b = x
        spans.append([a, b + step])
        if e.get("at") is not None:
            spans = [[max(sa, e["at"]), sb] for sa, sb in spans if sb > e["at"]]
        ov.append({"file": e["file"], "line": e["line"], "kind": e["kind"], "scene": e["scene"], "text": e["text"], "at": e.get("at"), "spans": spans})
    cam_out = []
    for e in cams.values():
        keys = e["keys"][0] if e["keys"] else []
        cam_out.append({"file": e["file"], "line": e["line"], "scene": e["scene"], "keys": keys})
    return {"cameras": cam_out, "overlays": ov}


# ---------------------------------------------------------------- komponen
SKIP_FN = {"draw_frame", "stage_group", "stage", "frame", "S", "Wd", "talk", "edge_of", "main"}


def components():
    g = STATE["g"] or {}
    scenes = scene_names()
    out = []
    for name, fn in sorted(g.items()):
        if not inspect.isfunction(fn) or name in scenes or name in SKIP_FN or name.startswith("_"):
            continue
        try:
            sig = inspect.signature(fn)
            ps = list(sig.parameters)
            f = inspect.getsourcefile(fn) or ""
            if not ps or ps[0] not in ("c", "ctx", "cr") or not is_user_file(f):
                continue
            if name in PRIMS:
                continue
            ln = inspect.getsourcelines(fn)[1]
            doc = (inspect.getdoc(fn) or "").split("\n")[0][:160]
            out.append({"name": name, "file": rel(f), "line": ln, "params": ps[1:], "doc": doc})
        except Exception:
            continue
    return out


GUESS = {"x": 500.0, "y": 560.0, "cx": 500.0, "cy": 560.0, "s": 1.0, "scale": 1.0, "k": 1.0, "a": 1.0, "r": 220.0,
         "n": 6, "w": 400.0, "h": 400.0, "size": 64.0, "base": 820.0, "x0": 300.0, "x1": 700.0, "y0": 300.0, "y1": 800.0,
         "frac": 0.6, "lab": "label", "label": "label", "s_": "Teks", "txt": "Teks", "text": "Teks", "mk": 1.0, "glow": 0.5,
         "hk": 1.0, "xl": 200.0, "xr": 800.0, "yb": 900.0}


def solo(name, t):
    g = STATE["g"] or {}
    fn = g.get(name)
    if fn is None:
        raise RuntimeError("komponen tidak ditemukan: %s" % name)
    sig = inspect.signature(fn)
    args = []
    kw = {}
    for i, (pn, p) in enumerate(sig.parameters.items()):
        if i == 0:
            continue
        if pn == "t":
            v = t
        elif p.default is not inspect.Parameter.empty:
            continue
        else:
            v = GUESS.get(pn, 1.0)
        if p.kind == p.KEYWORD_ONLY:
            kw[pn] = v
        else:
            args.append(v)
    W, H = 1000, 1180
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, W // 2, H // 2)
    c = cairo.Context(surf)
    c.set_source_rgb(0.96, 0.95, 0.92); c.paint()
    c.scale(0.5, 0.5)
    GROUP_IDS.clear(); TR.reset(False)
    err = None
    try:
        fn(c, *args, **kw)
    except Exception as e:
        err = "%s: %s" % (type(e).__name__, e)
    STATE["n"] += 1
    p = os.path.join(STATE["tmp"], "solo_%06d.png" % STATE["n"])
    surf.write_to_png(p)
    return {"png": p, "error": err, "args": [repr(a) for a in args]}


# ---------------------------------------------------------------- perintah
def cmd_load(m):
    STATE["script"] = os.path.abspath(m["script"])
    STATE["words"] = os.path.abspath(m["words"]) if m.get("words") else None
    STATE["args"] = m.get("args") or ["--out", "{tmp}", "--words", "{words}", "--still", "{t}"]
    STATE["root"] = os.path.abspath(m.get("root") or os.path.dirname(STATE["script"]))
    for p in m.get("paths") or []:
        if p and p not in sys.path:
            sys.path.insert(0, p)
    os.environ["OPUTMAZE_ROOT"] = STATE["root"]
    purge_user_modules()
    g, img = run_still(0.0)
    STATE["info"] = get_info(g, img)
    return STATE["info"]


def cmd_still(m):
    t = float(m["t"])
    trace = bool(m.get("trace"))
    g, img = run_still(t, trace=trace)
    if img is None:
        raise RuntimeError("skrip tidak menghasilkan gambar untuk t=%.2f" % t)
    out = {"t": t, "png": save_png(img), "w": img.size[0], "h": img.size[1]}
    if trace:
        descs = {}
        ops = []
        for (kind, bb, six, hit, lay) in TR.ops:
            if six not in descs:
                descs[six] = describe_stack(six)
            d = descs[six]
            ops.append({"kind": kind, "bbox": bb, "stack": six, "label": label_for(d, kind), "layer": lay})
        out["ops"] = ops
        out["stacks"] = {str(k): v for k, v in descs.items()}
    return out


def cmd_layers(m):
    """Daftar layer (komponen / opm.layer) yang tampil pada satu waktu, untuk timeline per-layer."""
    t = float(m["t"])
    run_still(t, trace=True)
    items = {}
    descs = {}
    for (kind, bb, six, hit, lay) in TR.ops:
        if kind.endswith(":group"):
            continue
        d = descs.get(six)
        if d is None:
            d = descs[six] = describe_stack(six)
        name = lay or label_for(d, kind)
        cs = d["callsite"]
        site = "%s:%s" % (cs["file"], cs["line"]) if cs else ""
        key = "%s|%s|%s" % (d["scene"] or "", name, site)
        it = items.get(key)
        if it is None:
            frs = [{k: f[k] for k in ("file", "line", "func", "def_line", "code")} for f in d["frames"][:4]]
            items[key] = {"key": key, "name": name, "scene": d["scene"], "component": d["component"], "layer": lay,
                          "kind": kind, "n": 1, "bbox": list(bb), "frames": frs}
        else:
            it["n"] += 1
            b = it["bbox"]
            it["bbox"] = [min(b[0], bb[0]), min(b[1], bb[1]), max(b[2], bb[2]), max(b[3], bb[3])]
    return {"t": t, "items": list(items.values())}


def cmd_pick(m):
    t = float(m["t"]); px = float(m["x"]); py = float(m["y"])
    g, img = run_still(t, pick=(px, py))
    hits = []
    seen = set()
    for (kind, bb, six, hit, lay) in reversed(TR.ops):
        if not hit:
            continue
        if kind.endswith(":group"):
            continue
        d = describe_stack(six)
        key = (six, kind)
        if key in seen:
            continue
        seen.add(key)
        hits.append({"kind": kind, "bbox": bb, "label": label_for(d, kind), "layer": lay, **d})
        if len(hits) >= 8:
            break
    # paint latar paling bawah: taruh di akhir
    hits.sort(key=lambda h: 1 if h["kind"].startswith("paint") or h["kind"].startswith("mask") else 0)
    return {"t": t, "x": px, "y": py, "hits": hits}


def handle(m):
    c = m.get("cmd")
    if c == "load":
        return cmd_load(m)
    if c == "still":
        return cmd_still(m)
    if c == "layers":
        return cmd_layers(m)
    if c == "pick":
        return cmd_pick(m)
    if c == "probe":
        return probe(float(m.get("step", 0.2)))
    if c == "components":
        return {"components": components()}
    if c == "solo":
        return solo(m["name"], float(m.get("t", 2.0)))
    if c == "ping":
        return {"pong": True, "python": sys.version.split()[0], "cairo": cairo.version}
    raise RuntimeError("perintah tidak dikenal: %r" % c)


def main():
    PROTO.write(json.dumps({"ready": True, "python": sys.version.split()[0], "cairo": cairo.version}) + "\n"); PROTO.flush()
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        rid = None
        try:
            m = json.loads(line)
            rid = m.get("id")
            t0 = time.time()
            res = handle(m)
            out = {"id": rid, "ok": True, "ms": int((time.time() - t0) * 1000), "res": res}
        except Exception as e:
            out = {"id": rid, "ok": False, "error": "%s: %s" % (type(e).__name__, e), "trace": traceback.format_exc()[-4000:]}
        PROTO.write(json.dumps(out, ensure_ascii=False) + "\n"); PROTO.flush()


if __name__ == "__main__":
    main()
