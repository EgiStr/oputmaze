---
name: oputmaze-konteks
description: Cara membaca blok [Konteks oputmaze] yang dilampirkan editor oputmaze ke setiap pesan (layer yang diklik dengan file:baris, rentang waktu, kunci kamera, stiker, kata narasi, komponen, model 3D, video referensi), lalu mengubah tepat bagian itu. Pakai setiap kali pesan berisi "[Konteks oputmaze]" atau menyebut oputmaze.
---

# Konteks oputmaze

oputmaze adalah editor video AI-first. Manusia menonton monitor dan timeline, memilih bagian, lalu meminta perubahan. Kamu yang menulis kode. Setiap pesan dari oputmaze diawali blok `[Konteks oputmaze]`.

## Isi blok konteks

- **Episode**: folder episode (cwd kamu), skrip adegan (`pipeline/*_2d.py`), berkas kata narasi (`words_final.json`), audio, waktu playhead.
- **Pilihan** (keranjang konteks), tiap butir salah satu dari:
  - `Layer` — benda yang diklik di monitor. Ada label layer, kotak batas (piksel 1080x1920), dan **tumpukan panggilan**: `file:baris fungsi()`. Baris paling atas di skrip episode adalah tempat menyunting. `komponen` = fungsi gambar (mis. `rock()`), `adegan` = fungsi `sc_xxx`. Potongan gambar layer ada di `.oputmaze/context/sel_NNN.png`; Read gambar itu bila perlu melihatnya.
  - `Adegan` — `sc_xxx`, indeks kalimat awal, transisi, detik mulai–selesai, `file:baris`.
  - `Rentang` — potongan waktu di timeline (detik a–b) dan kalimat narasi di dalamnya.
  - `Kamera` — daftar kunci `Cam([(t, zoom, x, y)])` dengan `file:baris`.
  - `Stiker/teks` — panggilan overlay (`sticker`, `chip_label`, `source_tag`, ...) dengan teks, waktu muncul, `file:baris`.
  - `Kata` — satu kata narasi: indeks kalimat, waktu mulai–selesai.
  - `Komponen` — fungsi gambar yang bisa dipakai ulang, tanda tangan parameter, docstring.
  - `Model 3D` — berkas `.sculta`/`.bd`/`.glb`, sudut az/el, waktu animasi, pratinjau PNG.
  - `Referensi` — folder `referensi/<nama>/` hasil analisis video referensi.
- **Usulan** — bila manusia menyeret sesuatu di timeline (mis. "geser awal adegan sc_batu ke 6.20 dtk", "kunci kamera 2 → t=3.1"), usulan itu tertulis apa adanya. Tugasmu mewujudkannya di kode **dengan jangkar kata**, bukan angka mentah (lihat skill `timing-kamera`).

## Cara kerja

1. Baca hanya baris yang disebut (Read dengan offset di sekitar baris itu). Jangan membaca ulang seluruh skrip kecuali perlu.
2. Ubah sesedikit mungkin di tempat yang ditunjuk. Pertahankan gaya kode yang ada.
3. Periksa hasil dengan still (skill `qa-frame`) pada waktu playhead dan waktu layer.
4. Jawab singkat, dalam bahasa yang dipakai manusia (bahasa Inggris bila tidak jelas): apa yang berubah (`file:baris`), dan detik berapa manusia sebaiknya melihat monitor.

oputmaze membuat checkpoint sebelum giliranmu dan memuat ulang pratinjau sesudahnya, jadi tidak perlu git commit.

## Alat yang tersedia

- `python <skrip> --out .oputmaze/qa --words <words> --still <t> [<t> ...]` → `still_XX.X.png`.
- `oputmaze render3d --in 3d/x.sculta --out .oputmaze/qa/x.png --res 512x512 --az 30 --el 20 --t 0.5` → still model 3D.
- `oputmaze check .` → uji cepat episode (JSON).
- `oputmaze render . --out export/hasil.mp4` → render video penuh (lama; hanya bila diminta).
- `python <OPUTMAZE_HOME>/tools/ref_analyze.py analyze|compare ...` → video referensi.
- `sculta`, `bonedry`, `jolteon` → mesin 3D (skill masing-masing).

## Modul `opm` (tersedia di PYTHONPATH saat dijalankan oputmaze)

```python
try:
    import opm
except ImportError:
    opm = None
with opm.layer(c, "satelit"):          # beri nama layer agar mudah diklik
    satellite(c, x, y)
opm.model3d(c, "3d/bts.sculta", x, y, w, h, az=30, el=15, anim=t - a)
```

Selalu jaga agar skrip tetap jalan tanpa oputmaze (`opm` boleh `None`).
