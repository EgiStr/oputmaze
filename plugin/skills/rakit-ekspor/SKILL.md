---
name: rakit-ekspor
description: Merender dan mengekspor video akhir episode oputmaze (frame paralel pycairo, gabung audio narasi, normalisasi kenyaringan, MP4 H.264 1080x1920) dan memeriksa hasilnya. Pakai saat diminta render, ekspor, atau unggah-siap.
---

# Render dan ekspor

- Perintah: `oputmaze render . --out export/<judul>.mp4 [--workers N]`. Ini menjalankan skrip episode per bagian (`--part k/n`), lalu ffmpeg: H.264 CRF 18, yuv420p, AAC 192k, loudnorm I=-14 LUFS, TP -1.5 dB.
- Di aplikasi, tombol Render melakukan hal yang sama dengan bilah kemajuan; log ada di `.oputmaze/render/render.log`.
- Cek hasil: `ffprobe -v error -show_entries format=duration:stream=width,height,codec_name -of compact export/<judul>.mp4`. Durasi harus sama dengan akhir narasi (selisih < 0.2 dtk), ukuran 1080x1920.
- Ambil 3 frame dari video jadi untuk cek cepat: `ffmpeg -ss 5 -i export/x.mp4 -frames:v 1 .oputmaze/qa/cek5.png`.
- Jangan mengunggah ke media sosial mana pun; pengunggahan adalah keputusan manusia.
