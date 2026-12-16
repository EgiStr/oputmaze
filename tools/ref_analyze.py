#!/usr/bin/env python3
"""ref_analyze: mempelajari video referensi untuk oputmaze.

  python ref_analyze.py analyze <video> --out <folder> [--ffmpeg <path>] [--fps 10]
  python ref_analyze.py compare <resep.json | video_ref> <video_kita> --out <folder> [--ffmpeg <path>]

analyze  -> resep.json, analisis.md, kontak.jpg, shots/shot_XX.jpg
compare  -> skor.json, banding.md (skor 0-100 per aspek: ritme, kamera, warna, tata letak, kenyaringan)

Mengukur rasa video (ritme potongan, gerak kamera, komposisi, warna, kenyaringan), bukan menyalin isinya.
Butuh: ffmpeg + ffprobe, numpy, Pillow. Lisensi: GPL-3.0-or-later.
"""
import argparse, json, math, os, re, shutil, subprocess, sys

try:
    import numpy as np
except ImportError:
    sys.exit("ref_analyze butuh numpy: python -m pip install numpy")
from PIL import Image, ImageDraw, ImageFont

NOWIN = 0x08000000 if os.name == "nt" else 0


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, creationflags=NOWIN, **kw)


def find_tools(ff):
    ffmpeg = ff or os.environ.get("OPUTMAZE_FFMPEG") or shutil.which("ffmpeg")
    if not ffmpeg or not (os.path.exists(ffmpeg) or shutil.which(ffmpeg)):
        sys.exit("ffmpeg tidak ditemukan (pasang ffmpeg atau isi --ffmpeg)")
    d, b = os.path.split(ffmpeg)
    probe = os.path.join(d, b.replace("ffmpeg", "ffprobe")) if d else shutil.which("ffprobe")
    if not probe or not (os.path.exists(probe) or shutil.which(probe)):
        probe = shutil.which("ffprobe")
    return ffmpeg, probe


def probe_video(ffprobe, path):
    info = {"duration": 0.0, "w": 0, "h": 0, "fps": 30.0, "audio": False}
    if ffprobe:
        r = run([ffprobe, "-v", "error", "-show_entries", "format=duration:stream=codec_type,width,height,r_frame_rate",
                 "-of", "json", path])
        try:
            j = json.loads(r.stdout.decode("utf-8", "replace"))
            info["duration"] = float(j.get("format", {}).get("duration", 0) or 0)
            for s in j.get("streams", []):
                if s.get("codec_type") == "video" and not info["w"]:
                    info["w"], info["h"] = int(s["width"]), int(s["height"])
                    n, _, d = s.get("r_frame_rate", "30/1").partition("/")
                    info["fps"] = float(n) / float(d or 1) if float(d or 1) else 30.0
                if s.get("codec_type") == "audio":
                    info["audio"] = True
        except Exception:
            pass
    return info


def read_frames(ffmpeg, path, fps, w, h):
    cmd = [ffmpeg, "-v", "error", "-i", path, "-vf", "fps=%g,scale=%d:%d:flags=area" % (fps, w, h),
           "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    r = run(cmd)
    if r.returncode != 0:
        sys.exit("ffmpeg gagal membaca video: " + r.stderr.decode("utf-8", "replace")[-400:])
    n = len(r.stdout) // (w * h * 3)
    if n == 0:
        sys.exit("video tidak berisi frame")
    return np.frombuffer(r.stdout[: n * w * h * 3], np.uint8).reshape(n, h, w, 3)


def loudness(ffmpeg, path, has_audio):
    if not has_audio:
        return None
    r = run([ffmpeg, "-hide_banner", "-nostats", "-i", path, "-vn", "-af", "loudnorm=print_format=json", "-f", "null", "-"])
    txt = r.stderr.decode("utf-8", "replace")
    m = re.search(r"\{[^{}]*\"input_i\"[^{}]*\}", txt, re.S)
    if not m:
        return None
    j = json.loads(m.group(0))
    f = lambda k: None if j.get(k) in (None, "-inf", "inf") else round(float(j[k]), 2)
    return {"lufs": f("input_i"), "true_peak": f("input_tp"), "lra": f("input_lra")}


# ---------------- pengukuran ----------------
def luma(fr):
    return fr[..., 0] * 0.299 + fr[..., 1] * 0.587 + fr[..., 2] * 0.114


def hist(fr):
    q = (fr // 32).astype(np.int32)
    idx = q[..., 0] * 64 + q[..., 1] * 8 + q[..., 2]
    hgt = np.bincount(idx.ravel(), minlength=512).astype(np.float64)
    return hgt / hgt.sum()


def detect_cuts(frames, fps):
    """Kembalikan daftar (indeks frame potong, jenis) dengan jenis 'potong' atau 'transisi'."""
    n = len(frames)
    if n < 3:
        return []
    H = np.stack([hist(f) for f in frames])
    L = np.stack([luma(f.astype(np.float32)) for f in frames])
    hd = np.r_[0, 0.5 * np.abs(np.diff(H, axis=0)).sum(1)]              # 0..1
    ld = np.r_[0, np.abs(np.diff(L, axis=0)).mean((1, 2)) / 255.0]
    score = 0.7 * hd + 0.3 * ld * 3
    med = np.median(score); mad = np.median(np.abs(score - med)) + 1e-6
    thr = max(0.28, med + 8 * mad)
    cuts = []
    minlen = max(2, int(round(0.3 * fps)))
    i = 1
    while i < n:
        if score[i] > thr and (not cuts or i - cuts[-1][0] >= minlen):
            cuts.append((i, "potong"))
        i += 1
    # transisi pelan: selisih kumulatif besar dalam jendela 0.6 dtk tanpa satu lonjakan
    win = max(3, int(round(0.6 * fps)))
    for i in range(win, n, max(1, win // 2)):
        if any(abs(i - c) < win * 2 for c, _ in cuts):
            continue
        d = 0.5 * np.abs(H[i] - H[i - win]).sum()
        if d > 0.55 and score[i - win + 1:i + 1].max() < thr:
            cuts.append((i - win // 2, "transisi"))
    cuts.sort()
    return cuts


def block_shift(a, b, R=4, B=12):
    """Pergeseran per blok dari a ke b (gradien), pencarian +-R piksel dengan subpiksel parabola."""
    h, w = a.shape
    nby, nbx = (h - 2 * R) // B, (w - 2 * R) // B
    if nby < 2 or nbx < 2:
        return None
    ys = R + np.arange(nby) * B; xs = R + np.arange(nbx) * B
    cost = np.empty((2 * R + 1, 2 * R + 1, nby, nbx))
    A = a[R:R + nby * B, R:R + nbx * B]
    for dy in range(-R, R + 1):
        for dx in range(-R, R + 1):
            Bs = b[R + dy:R + dy + nby * B, R + dx:R + dx + nbx * B]
            cost[dy + R, dx + R] = np.abs(A - Bs).reshape(nby, B, nbx, B).mean((1, 3))
    flat = cost.reshape(-1, nby, nbx)
    k = flat.argmin(0)
    iy, ix = np.divmod(k, 2 * R + 1)
    tex = A.reshape(nby, B, nbx, B).std((1, 3))
    sx = np.zeros((nby, nbx)); sy = np.zeros((nby, nbx))
    for j in range(nby):
        for i in range(nbx):
            cy, cx = iy[j, i], ix[j, i]
            c = cost[:, :, j, i]
            fx = fy = 0.0
            if 0 < cx < 2 * R:
                l, m, r = c[cy, cx - 1], c[cy, cx], c[cy, cx + 1]
                den = l - 2 * m + r
                fx = 0.5 * (l - r) / den if den > 1e-9 else 0.0
            if 0 < cy < 2 * R:
                u, m, d = c[cy - 1, cx], c[cy, cx], c[cy + 1, cx]
                den = u - 2 * m + d
                fy = 0.5 * (u - d) / den if den > 1e-9 else 0.0
            sx[j, i] = cx - R + fx; sy[j, i] = cy - R + fy
    good = (tex > 4.0) & (iy > 0) & (iy < 2 * R) & (ix > 0) & (ix < 2 * R)
    X = np.repeat((xs + B / 2)[None, :], nby, 0); Y = np.repeat((ys + B / 2)[:, None], nbx, 1)
    return X[good], Y[good], sx[good], sy[good]


def phase_shift(a, b):
    """Pergeseran global bulat dari a ke b dengan korelasi fase (menangani geser besar)."""
    h, w = a.shape
    win = np.outer(np.hanning(h), np.hanning(w))
    A = np.fft.fft2((a - a.mean()) * win); B = np.fft.fft2((b - b.mean()) * win)
    R = np.conj(A) * B
    R /= np.abs(R) + 1e-9
    c = np.abs(np.fft.ifft2(R))
    dy, dx = np.unravel_index(int(c.argmax()), c.shape)
    if dy > h // 2:
        dy -= h
    if dx > w // 2:
        dx -= w
    return int(dy), int(dx)


def fit_motion(a, b):
    """Model kamera b = s*(p-c) + c + t. Kembalikan (s-1, tx, ty) dalam satuan piksel frame kecil."""
    h, w = a.shape
    gy, gx = phase_shift(a, b)
    if abs(gy) > h // 3 or abs(gx) > w // 3:
        gy = gx = 0

    def err(dy, dx):
        ay, by, ax, bx = max(0, -dy), max(0, dy), max(0, -dx), max(0, dx)
        hh, ww = h - abs(dy), w - abs(dx)
        return float(np.abs(a[ay:ay + hh, ax:ax + ww] - b[by:by + hh, bx:bx + ww]).mean())
    if (gy or gx) and err(0, 0) <= err(gy, gx) * 1.1:
        gy = gx = 0          # pola berulang: pilih geser terkecil yang sama baiknya
    # potong bagian yang tumpang-tindih setelah geser global, lalu cari sisa per blok
    ay0, by0 = max(0, -gy), max(0, gy); ax0, bx0 = max(0, -gx), max(0, gx)
    hh, ww = h - abs(gy), w - abs(gx)
    r = block_shift(a[ay0:ay0 + hh, ax0:ax0 + ww], b[by0:by0 + hh, bx0:bx0 + ww])
    if r is None or len(r[0]) < 6:
        return None
    X, Y, sx, sy = r
    X = X + ax0; Y = Y + ay0; sx = sx + gx; sy = sy + gy
    cx, cy = w / 2, h / 2
    # sx = (s-1)*(X-cx) + tx ; sy = (s-1)*(Y-cy) + ty
    M = np.zeros((2 * len(X), 3)); v = np.r_[sx, sy]
    M[:len(X), 0] = X - cx; M[:len(X), 1] = 1
    M[len(X):, 0] = Y - cy; M[len(X):, 2] = 1
    sol = None
    keep = np.ones(len(v), bool)
    # lapisan diam (judul, takarir, bingkai) sering menutupi gerak kamera di dalam panggung:
    # bila cukup banyak blok bergerak, ukur gerak dari blok yang bergerak saja
    mv = np.hypot(sx, sy) > 0.25
    if mv.sum() >= max(6, 0.2 * len(sx)):
        keep = np.r_[mv, mv]
    for _ in range(3):                 # buang pencilan (objek yang bergerak sendiri)
        sol, *_ = np.linalg.lstsq(M[keep], v[keep], rcond=None)
        res = np.abs(M @ sol - v)
        lim = max(0.35, 2.5 * np.median(res[keep]))
        nk = res < lim
        if nk.sum() < 8:
            break
        keep = nk
    return float(sol[0]), float(sol[1]), float(sol[2])


def grad(f):
    g = luma(f.astype(np.float32))
    gx = np.zeros_like(g); gy = np.zeros_like(g)
    gx[:, 1:-1] = g[:, 2:] - g[:, :-2]; gy[1:-1] = g[2:] - g[:-2]
    return g, np.hypot(gx, gy)


def shot_camera(frames, a, b, fps):
    """Laju zoom (per detik, 0.1 = membesar 10%/dtk) dan geser (lebar layar per detik)."""
    n = b - a
    if n < 4:
        return {"jenis": "diam", "zoom_per_s": 0.0, "pan_x_per_s": 0.0, "pan_y_per_s": 0.0, "goyang": 0.0}
    k = max(1, min(int(round(0.5 * fps)), n // 3))
    zs, xs, ys = [], [], []
    for i in range(a, b - k, max(1, k // 2)):
        g1 = luma(frames[i].astype(np.float32)); g2 = luma(frames[i + k].astype(np.float32))
        m = fit_motion(g1, g2)
        if m:
            zs.append(m[0]); xs.append(m[1]); ys.append(m[2])
    if not zs:
        return {"jenis": "diam", "zoom_per_s": 0.0, "pan_x_per_s": 0.0, "pan_y_per_s": 0.0, "goyang": 0.0}
    h, w = frames.shape[1:3]
    dt = k / fps
    zs, xs, ys = np.array(zs), np.array(xs), np.array(ys)
    # kamera sering bergerak hanya sebagian shot (mis. zoom sampai kata tertentu, lalu diam)
    moving = (np.abs(zs) / dt > 0.012) | (np.abs(xs) / w / dt > 0.02) | (np.abs(ys) / h / dt > 0.02)
    part = float(moving.mean())
    sel = moving if moving.sum() >= max(2, 0.35 * len(zs)) else np.ones(len(zs), bool)
    z = float(np.median(zs[sel])) / dt
    px = -float(np.median(xs[sel])) / w / dt          # kamera geser kanan -> isi bergeser kiri
    py = -float(np.median(ys[sel])) / h / dt
    xs, ys = list(xs), list(ys)
    mad = lambda v: float(np.median(np.abs(np.array(v) - np.median(v))))
    shake = (mad(xs) / w + mad(ys) / h) / dt if len(xs) > 2 else 0.0
    if abs(z) < 0.012 and abs(px) < 0.02 and abs(py) < 0.02:
        kind = "diam"
    elif abs(z) >= 0.012 and abs(z) * 1.5 >= max(abs(px), abs(py)):
        kind = "zoom masuk" if z > 0 else "zoom keluar"
    else:
        kind = ("geser kanan" if px > 0 else "geser kiri") if abs(px) >= abs(py) else ("geser bawah" if py > 0 else "geser atas")
    return {"jenis": kind, "zoom_per_s": round(z, 4), "pan_x_per_s": round(px, 4), "pan_y_per_s": round(py, 4),
            "porsi_gerak": round(part, 2), "goyang": round(shake, 4)}


def kmeans(px, k, it=12, seed=1):
    px = px.astype(np.float32)
    if len(px) <= k:
        return px, np.ones(len(px)) / max(1, len(px))
    rng = np.random.default_rng(seed)
    c = px[rng.choice(len(px), k, replace=False)]
    for _ in range(it):
        d = ((px[:, None, :] - c[None]) ** 2).sum(-1)
        lab = d.argmin(1)
        for j in range(k):
            sel = px[lab == j]
            if len(sel):
                c[j] = sel.mean(0)
    d = ((px[:, None, :] - c[None]) ** 2).sum(-1); lab = d.argmin(1)
    wts = np.bincount(lab, minlength=k) / len(lab)
    o = np.argsort(-wts)
    return c[o], wts[o]


def hexc(c):
    return "#%02x%02x%02x" % tuple(int(max(0, min(255, round(v)))) for v in c)


def palette(frames, k, n=6000, seed=1):
    px = frames.reshape(-1, 3)
    rng = np.random.default_rng(seed)
    px = px[rng.choice(len(px), min(n, len(px)), replace=False)]
    c, w = kmeans(px, k, seed=seed)
    return [{"warna": hexc(ci), "porsi": round(float(wi), 3)} for ci, wi in zip(c, w) if wi > 0.01]


def attention(fr):
    """Pusat perhatian kasar: tepi kuat + warna yang menyimpang dari rata-rata."""
    f = fr.astype(np.float32)
    _, gm = grad(fr)
    dev = np.sqrt(((f - f.reshape(-1, 3).mean(0)) ** 2).sum(-1))
    s = gm / (gm.mean() + 1e-6) + dev / (dev.mean() + 1e-6)
    s = np.where(s > np.percentile(s, 80), s, 0)
    if s.sum() <= 0:
        return 0.5, 0.5
    h, w = s.shape
    yy, xx = np.mgrid[0:h, 0:w]
    return float((s * xx).sum() / s.sum() / w), float((s * yy).sum() / s.sum() / h)


def text_bands(fr, nb=8):
    """Perkiraan pita horizontal yang berisi teks (tepi rapat berkontras tinggi)."""
    _, gm = grad(fr)
    h = gm.shape[0]
    strong = gm > max(60.0, np.percentile(gm, 92))
    out = []
    for i in range(nb):
        band = strong[i * h // nb:(i + 1) * h // nb]
        dens = band.mean()
        rows = band.mean(1)
        trans = np.abs(np.diff(band.astype(np.int8), axis=1)).mean()
        if dens > 0.06 and trans > 0.05 and (rows > 0.04).mean() > 0.3:
            out.append(i)
    return out


def grid_cell(x, y):
    col = min(2, int(x * 3)); row = min(2, int(y * 3))
    return ["atas", "tengah", "bawah"][row] + "-" + ["kiri", "tengah", "kanan"][col]


def analyze(video, out, ffmpeg_arg=None, fps=10.0, quiet=False):
    ffmpeg, ffprobe = find_tools(ffmpeg_arg)
    info = probe_video(ffprobe, video)
    W0, H0 = info["w"] or 1080, info["h"] or 1920
    sc = 192.0 / max(W0, H0)
    w = max(32, int(round(W0 * sc / 2)) * 2); h = max(32, int(round(H0 * sc / 2)) * 2)
    frames = read_frames(ffmpeg, video, fps, w, h)
    n = len(frames)
    dur = info["duration"] or n / fps
    cuts = detect_cuts(frames, fps)
    bounds = [0] + [c for c, _ in cuts] + [n]
    kinds = ["awal"] + [k for _, k in cuts]
    os.makedirs(os.path.join(out, "shots"), exist_ok=True)
    shots = []
    for si in range(len(bounds) - 1):
        a, b = bounds[si], bounds[si + 1]
        if b <= a:
            continue
        seg = frames[a:b]
        mid = seg[len(seg) // 2]
        cam = shot_camera(frames, a, b, fps)
        ax, ay = attention(mid)
        lum = luma(seg.astype(np.float32))
        shots.append({
            "no": len(shots) + 1,
            "mulai": round(a / fps, 2), "selesai": round(b / fps, 2), "durasi": round((b - a) / fps, 2),
            "masuk": kinds[si],
            "kamera": cam,
            "kecerahan": round(float(lum.mean()) / 255, 3), "kontras": round(float(lum.std()) / 255, 3),
            "palet": palette(seg[:: max(1, len(seg) // 6)], 3, n=2500, seed=si + 1),
            "fokus": {"x": round(ax, 3), "y": round(ay, 3), "sel": grid_cell(ax, ay)},
            "pita_teks": text_bands(mid),
        })
    # frame tengah tiap shot dalam resolusi lebih besar, untuk dilihat Claude
    thumbs = []
    for s in shots:
        t = (s["mulai"] + s["selesai"]) / 2
        p = os.path.join(out, "shots", "shot_%02d.jpg" % s["no"])
        run([ffmpeg, "-v", "error", "-y", "-ss", "%.3f" % t, "-i", video, "-frames:v", "1",
             "-vf", "scale=360:-2", "-q:v", "3", p])
        thumbs.append(p if os.path.exists(p) else None)
    contact_sheet(shots, thumbs, os.path.join(out, "kontak.jpg"))
    durs = np.array([s["durasi"] for s in shots]) if shots else np.array([dur])
    kinds_count = {}
    for s in shots:
        kinds_count[s["kamera"]["jenis"]] = kinds_count.get(s["kamera"]["jenis"], 0) + 1
    focus_hist = [0] * 9
    for s in shots:
        fx, fy = s["fokus"]["x"], s["fokus"]["y"]
        focus_hist[min(2, int(fy * 3)) * 3 + min(2, int(fx * 3))] += s["durasi"]
    tb = [0] * 8
    for s in shots:
        for b in s["pita_teks"]:
            tb[b] += s["durasi"]
    resep = {
        "versi": 1,
        "sumber": os.path.basename(video),
        "video": {"durasi": round(dur, 2), "lebar": W0, "tinggi": H0, "fps": round(info["fps"], 3),
                  "orientasi": "vertikal" if H0 > W0 else ("horizontal" if W0 > H0 else "persegi")},
        "ritme": {"jumlah_shot": len(shots), "durasi_rata": round(float(durs.mean()), 2),
                  "durasi_median": round(float(np.median(durs)), 2), "durasi_min": round(float(durs.min()), 2),
                  "durasi_max": round(float(durs.max()), 2),
                  "potong_per_menit": round(60.0 * max(0, len(shots) - 1) / max(dur, 0.1), 1),
                  "transisi_pelan": sum(1 for _, k in cuts if k == "transisi")},
        "kamera": {"jenis": kinds_count,
                   "zoom_rata_abs": round(float(np.mean([abs(s["kamera"]["zoom_per_s"]) for s in shots])) if shots else 0, 4),
                   "geser_rata_abs": round(float(np.mean([abs(s["kamera"]["pan_x_per_s"]) + abs(s["kamera"]["pan_y_per_s"]) for s in shots])) if shots else 0, 4)},
        "warna": {"palet": palette(frames[:: max(1, n // 40)], 6),
                  "kecerahan": round(float(np.mean([s["kecerahan"] for s in shots])), 3) if shots else 0,
                  "kontras": round(float(np.mean([s["kontras"] for s in shots])), 3) if shots else 0},
        "tata_letak": {"fokus_grid": [round(v / max(dur, 0.1), 3) for v in focus_hist],
                       "pita_teks": [round(v / max(dur, 0.1), 3) for v in tb]},
        "suara": loudness(ffmpeg, video, info["audio"]),
        "shots": shots,
        "catatan": "Angka mesin dari frame berresolusi kecil (%dx%d, %g fps). Gerak kamera dan pita teks adalah perkiraan." % (w, h, fps),
    }
    with open(os.path.join(out, "resep.json"), "w", encoding="utf-8") as f:
        json.dump(resep, f, ensure_ascii=False, indent=1)
    with open(os.path.join(out, "analisis.md"), "w", encoding="utf-8") as f:
        f.write(report_md(resep))
    if not quiet:
        print(json.dumps({"ok": True, "out": out, "shots": len(shots), "durasi": round(dur, 2)}))
    return resep


def contact_sheet(shots, thumbs, path):
    imgs = [Image.open(p).convert("RGB") if p else None for p in thumbs]
    ok = [im for im in imgs if im is not None]
    if not ok:
        Image.new("RGB", (400, 100), (30, 30, 34)).save(path, quality=85)
        return
    tw = 240
    th = int(round(ok[0].height * tw / ok[0].width))
    cols = min(6, max(1, len(imgs)))
    rows = (len(imgs) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * (tw + 8) + 8, rows * (th + 30) + 8), (24, 24, 28))
    d = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.load_default(size=14)
    except TypeError:
        font = ImageFont.load_default()
    for i, (s, im) in enumerate(zip(shots, imgs)):
        x = 8 + (i % cols) * (tw + 8); y = 8 + (i // cols) * (th + 30)
        if im is not None:
            sheet.paste(im.resize((tw, th)), (x, y))
        d.text((x, y + th + 4), "#%d %.1f-%.1fs %s" % (s["no"], s["mulai"], s["selesai"], s["kamera"]["jenis"]),
               fill=(220, 220, 225), font=font)
    sheet.save(path, quality=88)


def report_md(r):
    v, rt, cam, wr, tl = r["video"], r["ritme"], r["kamera"], r["warna"], r["tata_letak"]
    L = ["# Analisis referensi: %s" % r["sumber"], "",
         "%s, %dx%d, %.1f dtk, %.0f fps." % (v["orientasi"].capitalize(), v["lebar"], v["tinggi"], v["durasi"], v["fps"]), "",
         "## Ritme",
         "- %d shot, rata-rata %.2f dtk (median %.2f, rentang %.2f–%.2f)." % (rt["jumlah_shot"], rt["durasi_rata"], rt["durasi_median"], rt["durasi_min"], rt["durasi_max"]),
         "- %.1f potongan per menit; %d transisi pelan." % (rt["potong_per_menit"], rt["transisi_pelan"]), "",
         "## Kamera",
         "- " + ", ".join("%s: %d shot" % (k, n) for k, n in sorted(cam["jenis"].items(), key=lambda x: -x[1])),
         "- Rata-rata laju zoom %.1f%%/dtk, geser %.1f%% lebar layar/dtk." % (cam["zoom_rata_abs"] * 100, cam["geser_rata_abs"] * 100), "",
         "## Warna",
         "- Palet utama: " + ", ".join("%s (%d%%)" % (p["warna"], round(p["porsi"] * 100)) for p in wr["palet"]),
         "- Kecerahan %.2f, kontras %.2f (0–1)." % (wr["kecerahan"], wr["kontras"]), "",
         "## Tata letak",
         "- Fokus paling sering: " + ", ".join(
             "%s %d%%" % (grid_cell((i % 3 + 0.5) / 3, (i // 3 + 0.5) / 3), round(p * 100))
             for i, p in sorted(enumerate(tl["fokus_grid"]), key=lambda x: -x[1])[:3] if p > 0),
         "- Pita teks (perkiraan, 8 pita atas ke bawah): " + (", ".join("pita %d %d%%" % (i + 1, round(p * 100)) for i, p in enumerate(tl["pita_teks"]) if p > 0.05) or "tidak jelas"), ""]
    if r.get("suara"):
        s = r["suara"]
        L += ["## Suara", "- Kenyaringan %s LUFS, puncak %s dBTP, rentang %s LU." % (s["lufs"], s["true_peak"], s["lra"]), ""]
    L += ["## Daftar shot", "", "| # | waktu | durasi | masuk | kamera | fokus | palet |", "|---|---|---|---|---|---|---|"]
    for s in r["shots"]:
        L.append("| %d | %.1f–%.1f | %.2f | %s | %s | %s | %s |" % (
            s["no"], s["mulai"], s["selesai"], s["durasi"], s["masuk"], s["kamera"]["jenis"], s["fokus"]["sel"],
            " ".join(p["warna"] for p in s["palet"])))
    L += ["", "Lihat `kontak.jpg` dan `shots/`. Tiru ritme, kamera, komposisi, dan rasa warnanya dengan ilustrasi sendiri; jangan menyalin gambar, karakter, logo, atau teks referensi.", ""]
    return "\n".join(L)


# ---------------- banding ----------------
def _hex2rgb(h):
    h = h.lstrip("#")
    return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], np.float32)


def _lab(rgb):
    c = rgb / 255.0
    c = np.where(c > 0.04045, ((c + 0.055) / 1.055) ** 2.4, c / 12.92)
    M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = M @ c / np.array([0.9505, 1.0, 1.089])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    return np.array([116 * f[1] - 16, 500 * (f[0] - f[1]), 200 * (f[1] - f[2])])


def palette_distance(pa, pb):
    """Jarak palet berbobot (Lab, rata-rata dua arah)."""
    A = [(_lab(_hex2rgb(p["warna"])), p["porsi"]) for p in pa]
    B = [(_lab(_hex2rgb(p["warna"])), p["porsi"]) for p in pb]
    if not A or not B:
        return 100.0

    def one(X, Y):
        tot = sum(w for _, w in X) or 1
        return sum(w * min(np.linalg.norm(x - y) for y, _ in Y) for x, w in X) / tot
    return 0.5 * (one(A, B) + one(B, A))


def hist_sim(a, b):
    a = np.array(a, float); b = np.array(b, float)
    if a.sum() <= 0 or b.sum() <= 0:
        return 0.5
    return float(np.minimum(a / a.sum(), b / b.sum()).sum())


def ratio_score(x, y, k=1.4):
    if x <= 0 and y <= 0:
        return 100.0
    x, y = max(x, 1e-3), max(y, 1e-3)
    return 100.0 * math.exp(-k * abs(math.log(x / y)))


def compare(ref, ours, out):
    s = {}
    # ritme: panjang shot dan potongan per menit
    s["ritme"] = round(0.5 * ratio_score(ref["ritme"]["durasi_median"], ours["ritme"]["durasi_median"]) +
                       0.5 * ratio_score(ref["ritme"]["potong_per_menit"] + 0.5, ours["ritme"]["potong_per_menit"] + 0.5), 1)
    # kamera: sebaran jenis gerak + besar laju
    allk = set(ref["kamera"]["jenis"]) | set(ours["kamera"]["jenis"])
    ha = [ref["kamera"]["jenis"].get(k, 0) for k in allk]; hb = [ours["kamera"]["jenis"].get(k, 0) for k in allk]
    s["kamera"] = round(0.6 * 100 * hist_sim(ha, hb) +
                        0.2 * ratio_score(ref["kamera"]["zoom_rata_abs"] + 0.01, ours["kamera"]["zoom_rata_abs"] + 0.01, 1.0) +
                        0.2 * ratio_score(ref["kamera"]["geser_rata_abs"] + 0.01, ours["kamera"]["geser_rata_abs"] + 0.01, 1.0), 1)
    # warna: jarak palet di Lab + kecerahan/kontras
    pd = palette_distance(ref["warna"]["palet"], ours["warna"]["palet"])
    s["warna"] = round(0.7 * max(0.0, 100 - 2.0 * pd) +
                       0.15 * max(0.0, 100 - 250 * abs(ref["warna"]["kecerahan"] - ours["warna"]["kecerahan"])) +
                       0.15 * max(0.0, 100 - 400 * abs(ref["warna"]["kontras"] - ours["warna"]["kontras"])), 1)
    # tata letak: sebaran fokus 3x3 dan pita teks
    s["tata_letak"] = round(0.7 * 100 * hist_sim(ref["tata_letak"]["fokus_grid"], ours["tata_letak"]["fokus_grid"]) +
                            0.3 * 100 * hist_sim([v + 0.01 for v in ref["tata_letak"]["pita_teks"]],
                                                 [v + 0.01 for v in ours["tata_letak"]["pita_teks"]]), 1)
    if ref.get("suara") and ours.get("suara") and ref["suara"].get("lufs") is not None and ours["suara"].get("lufs") is not None:
        s["kenyaringan"] = round(max(0.0, 100 - 8 * abs(ref["suara"]["lufs"] - ours["suara"]["lufs"])), 1)
    if ref["video"]["orientasi"] != ours["video"]["orientasi"]:
        s["tata_letak"] = round(s["tata_letak"] * 0.6, 1)
    wts = {"ritme": 0.25, "kamera": 0.25, "warna": 0.2, "tata_letak": 0.2, "kenyaringan": 0.1}
    tw = sum(wts[k] for k in s)
    total = round(sum(s[k] * wts[k] for k in s) / tw, 1)
    saran = []
    for k, v in sorted(s.items(), key=lambda x: x[1]):
        if v >= 90:
            continue
        if k == "ritme":
            saran.append("Ritme: referensi median shot %.2f dtk dan %.1f potongan/menit; kita %.2f dtk dan %.1f. %s" % (
                ref["ritme"]["durasi_median"], ref["ritme"]["potong_per_menit"], ours["ritme"]["durasi_median"], ours["ritme"]["potong_per_menit"],
                "Pecah adegan jadi shot lebih pendek." if ours["ritme"]["durasi_median"] > ref["ritme"]["durasi_median"] else "Gabungkan shot atau tahan adegan lebih lama."))
        elif k == "kamera":
            saran.append("Kamera: referensi %s; kita %s. Laju zoom referensi %.1f%%/dtk, kita %.1f%%/dtk." % (
                ref["kamera"]["jenis"], ours["kamera"]["jenis"], ref["kamera"]["zoom_rata_abs"] * 100, ours["kamera"]["zoom_rata_abs"] * 100))
        elif k == "warna":
            saran.append("Warna: palet referensi %s; kita %s (jarak Lab %.0f). Kecerahan %.2f vs %.2f." % (
                " ".join(p["warna"] for p in ref["warna"]["palet"]), " ".join(p["warna"] for p in ours["warna"]["palet"]), pd,
                ref["warna"]["kecerahan"], ours["warna"]["kecerahan"]))
        elif k == "tata_letak":
            saran.append("Tata letak: pindahkan objek utama ke sel yang paling sering dipakai referensi (lihat fokus_grid di resep).")
        elif k == "kenyaringan":
            saran.append("Kenyaringan: referensi %s LUFS, kita %s LUFS." % (ref["suara"]["lufs"], ours["suara"]["lufs"]))
    res = {"total": total, "skor": s, "saran": saran}
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "skor.json"), "w", encoding="utf-8") as f:
        json.dump(res, f, ensure_ascii=False, indent=1)
    L = ["# Banding dengan referensi", "", "**Total: %.1f / 100**" % total, ""]
    L += ["- %s: %.1f" % (k.replace("_", " ").capitalize(), v) for k, v in s.items()]
    if saran:
        L += ["", "## Yang paling jauh", ""] + ["- " + x for x in saran]
    with open(os.path.join(out, "banding.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(L) + "\n")
    print(json.dumps(res, ensure_ascii=False))
    return res


def main():
    ap = argparse.ArgumentParser(description="Analisis video referensi untuk oputmaze")
    sub = ap.add_subparsers(dest="cmd", required=True)
    a = sub.add_parser("analyze"); a.add_argument("video"); a.add_argument("--out", required=True)
    a.add_argument("--ffmpeg"); a.add_argument("--fps", type=float, default=10.0)
    c = sub.add_parser("compare"); c.add_argument("ref"); c.add_argument("ours"); c.add_argument("--out", required=True)
    c.add_argument("--ffmpeg"); c.add_argument("--fps", type=float, default=10.0)
    args = ap.parse_args()
    if args.cmd == "analyze":
        analyze(args.video, args.out, args.ffmpeg, args.fps)
    else:
        if args.ref.lower().endswith(".json"):
            with open(args.ref, encoding="utf-8") as f:
                ref = json.load(f)
        else:
            ref = analyze(args.ref, os.path.join(args.out, "ref"), args.ffmpeg, args.fps, quiet=True)
        ours = analyze(args.ours, os.path.join(args.out, "kita"), args.ffmpeg, args.fps, quiet=True)
        compare(ref, ours, args.out)


if __name__ == "__main__":
    main()
