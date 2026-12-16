---
name: referensi-video
description: Mempelajari video referensi (potongan adegan, ritme, gerak kamera, komposisi, palet warna, kenyaringan) dengan tools/ref_analyze.py, lalu membangun ulang video episode agar terasa sama memakai aset dan ilustrasi sendiri, dan mengukur kemiripannya. Pakai saat manusia memberi video referensi atau meminta "buat mirip video ini".
---

# Video referensi

Tujuan "mirip 99%" berarti **rasa** videonya sama: ritme potongan, gerak kamera, tata letak, rasa warna, kenyaringan. Isinya tetap milik kita: ilustrasi, karakter, teks, dan narasi sendiri. Jangan menyalin gambar, karakter, logo, teks, musik, atau rekaman dari referensi, dan jangan menempel frame referensi ke video kita.

## 1. Analisis

```
python "$OPUTMAZE_HOME/tools/ref_analyze.py" analyze referensi/sumber/video.mp4 --out referensi/<nama>
```
Hasil di `referensi/<nama>/`:
- `resep.json` — angka mesin: `shots[]` (mulai, durasi, gerak kamera `zoom_per_s`/`pan_x_per_s`/`pan_y_per_s`, kecerahan, palet, posisi pusat perhatian di grid 3x3, zona teks), `pacing` (rata-rata/median durasi shot, potongan per menit), `palette` global, `loudness`.
- `analisis.md` — ringkasan yang mudah dibaca.
- `kontak.jpg` — lembar kontak satu frame per shot; `shots/shot_XX.jpg` frame tengah tiap shot. Read gambar-gambar ini untuk memahami komposisi dan gaya, tapi jangan menjiplaknya.

## 2. Petakan ke episode

Buat `referensi/<nama>/rencana.md` berisi tabel: shot referensi → adegan kita (`sc_xxx`), kalimat narasi, durasi target, kurva kamera, posisi objek utama, palet yang disesuaikan ke palet episode. Bila jumlah kalimat tidak cocok dengan jumlah shot, gabungkan/pecah dengan mengikuti ritme (potongan per menit) bukan jumlah mutlak.

## 3. Bangun

Sunting adegan (skill `adegan-2d`, `timing-kamera`, `adegan-3d`). Pertahankan semua aturan gaya Ngulik.

## 4. Ukur dan setel

Render video kita (`oputmaze render . --out export/coba.mp4`), lalu:
```
python "$OPUTMAZE_HOME/tools/ref_analyze.py" compare referensi/<nama>/resep.json export/coba.mp4 --out referensi/<nama>/banding
```
Skor 0–100 per aspek (ritme, kamera, warna, tata letak, kenyaringan) dan total di `banding/skor.json` dan `banding/banding.md`, berikut saran aspek mana yang paling jauh. Setel aspek terendah, ulangi sampai total ≥ 90 atau tiga putaran, lalu laporkan skor dan sisa perbedaannya dengan jujur.
