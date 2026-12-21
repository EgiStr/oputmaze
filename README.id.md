<p align="center">
  <img src="assets/brand/oputmaze-lockup.png" alt="oputmaze" width="420">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Bahasa Indonesia</b>
</p>

<p align="center">
  <img src="docs/media/app.gif" alt="oputmaze memutar episode contoh" width="100%">
</p>

Editor video **AI-first** untuk Claude Code. Claude yang mengedit, kamu yang melihat, memilih, dan mengarahkan.

oputmaze adalah aplikasi desktop Rust. Video dibuat dari kode (skrip Python + pycairo untuk 2D, Sculta → BoneDry → Jolteon untuk 3D), dan semua perubahan dikerjakan oleh `claude` (Claude Code CLI milikmu sendiri) yang berjalan tanpa layar di belakang aplikasi. oputmaze tidak pernah menyentuh akun atau token Claude kamu: ia hanya menjalankan program `claude` yang sudah kamu pasang dan login.

> English summary: oputmaze is a Rust desktop "AI-first" video editor. Videos are code (Python/pycairo 2D scenes, Sculta → BoneDry → Jolteon 3D). You watch, click what you want changed, and type a direction; your own headless Claude Code does the edit, with checkpoints you can roll back. GPL-3.0.

## Yang bisa dilakukan

- **Monitor**: pratinjau frame pada detik mana pun. Arahkan kursor untuk melihat objek; klik objek (mis. ilustrasi laut) dan fungsi yang menggambarnya, beserta file dan barisnya, otomatis masuk ke konteks Claude.
- **Adegan, layer, komponen**: daftar adegan dan komponen 2D/3D dari skrip episode. Klik untuk melampirkan ke Claude atau melihatnya sendirian (solo).
- **Timeline**: trek adegan, kamera, stiker/overlay, kata narasi, dan gelombang suara. Geser batas adegan, kunci kamera, atau stiker; hasil geseran menjadi *usulan* yang dikirim ke Claude, bukan edit langsung.
- **Panel Claude**: tulis arahan seperti "ganti ilustrasi laut jadi kabel bawah laut", "geser zoom ke kata 'frekuensi'", "ubah konsep adegan 3". Claude mendapat blok konteks berisi pilihanmu, waktu, adegan, dan kata narasi. Teks Claude, alat yang dipakai, biaya, dan ringkasan diff tampil langsung.
- **Checkpoint**: setiap giliran Claude disimpan; satu klik untuk kembali.
- **3D**: jendela pratinjau model `.sculta`, `.bd`, atau `.glb` di detik tertentu, dan layer 3D di dalam adegan 2D lewat `opm.model3d(...)`.
- **Referensi video**: berikan video contoh, oputmaze mengukur ritme potongan, gerak kamera, komposisi, warna, dan kenyaringan, lalu membandingkannya dengan video kita dan memberi skor serta saran. Yang ditiru adalah ritme dan gaya, **bukan** gambar, karakter, atau footage milik orang lain.
- **Render**: ekspor MP4 1080x1920 30 fps dengan audio, paralel.

## Pasang di Windows

1. Unduh dari halaman Releases salah satu:
   - `oputmaze-vX.Y.Z-windows-x64-setup.exe` (installer, tanpa hak admin), atau
   - `oputmaze-vX.Y.Z-windows-x64.zip` (portabel, ekstrak di mana saja).
   File belum ditandatangani, jadi Windows SmartScreen akan memberi peringatan. Pilih **More info → Run anyway**.
2. Jalankan **Pasang kebutuhan** dari Start Menu (atau `scripts\setup-windows.ps1`). Skrip ini memasang lewat winget: Python 3.12 + pycairo + Pillow + numpy, ffmpeg, Git, Node.js, dan Claude Code.
3. Buka terminal baru, ketik `claude`, lalu login sekali.
4. Buka oputmaze → **Health check**. Semua harus hijau.
5. Buka folder episode (contoh: `examples\demo-episode`).

Sculta, BoneDry, dan Jolteon sudah ikut di folder `bin\`.

## Folder episode

```
episode/
  oputmaze.json        # dibuat otomatis kalau belum ada
  pipeline/*.py        # skrip adegan (gaya Ngulik: sc_xxx(c,t,a), SCENES, Clock, Cam)
  audio/narasi.wav     # narasi
  audio/words.json     # waktu per kata
  3d/*.sculta          # model 3D
```

`oputmaze.json` berisi skrip utama, file kata, audio, dan argumen untuk mengambil satu frame (`--still t`) dan untuk merender (`--part k/n`). Lihat `examples/demo-episode`.

## Baris perintah

```
oputmaze [folder-episode]                         buka aplikasi
oputmaze doctor                                   cek Python, pycairo, Claude Code, ffmpeg, alat 3D
oputmaze check <episode> [--png out.png]          uji episode tanpa GUI, keluaran JSON
oputmaze render <episode> [--out x.mp4] [--workers N]
oputmaze render3d --in model.sculta --out x.png [--t detik --az --el ...]
oputmaze ask <episode> "permintaan"               satu giliran Claude tanpa GUI
python tools/ref_analyze.py analyze contoh.mp4 --out analisis/
python tools/ref_analyze.py compare analisis/resep.json video_kita.mp4 --out banding/
```

## Cara oputmaze memakai Claude Code

oputmaze menjalankan:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
  --permission-mode acceptEdits --allowedTools <daftar> \
  --plugin-dir <oputmaze>/plugin --add-dir <episode> --append-system-prompt <aturan oputmaze>
```

Folder `plugin/` adalah plugin Claude Code berisi skill: `oputmaze-konteks`, `adegan-2d`, `adegan-3d`, `timing-kamera`, `qa-frame`, `rakit-ekspor`, `referensi-video`, `ngulik-gaya`, serta skill alat `sculta`, `bonedry`, `jolteon`. Pemakaian dihitung dari langganan atau akun Claude Code milikmu.

## Batasan v0.1

- Hanya Windows x64 yang punya paket rilis; Linux bisa dibangun dari sumber (`cargo build --release`). macOS belum diuji.
- Pratinjau 3D memakai renderer jalur cepat Jolteon; render path-traced lambat.
- Analisis referensi bekerja di resolusi kecil (±192 px) agar cepat; kamera diperkirakan per shot, bukan per frame.
- Pemutaran audio butuh perangkat suara.

## Membangun dari sumber

```
cargo build --release
```
Linux butuh `libxkbcommon`, `libgtk-3`, `libasound2`. Taruh `jolteon`, `bonedry`, `sculta` di `bin/` atau di PATH.

## Lisensi

GPL-3.0-or-later. Lihat `LICENSE` dan `THIRD_PARTY.md`.
