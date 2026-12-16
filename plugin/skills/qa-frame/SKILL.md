---
name: qa-frame
description: Memeriksa hasil edit video dengan merender gambar diam (still) dari skrip episode dan membacanya sendiri sebelum melapor. Pakai setelah setiap perubahan pada adegan, timing, kamera, atau layer 3D di oputmaze.
---

# QA frame

1. Render still di waktu yang relevan (playhead dari konteks, awal adegan yang disunting, kunci kamera, saat stiker muncul):
   `python pipeline/<skrip>_2d.py --out .oputmaze/qa --words <words_final.json> --still 3.2 4.0 6.5`
   Hasil: `.oputmaze/qa/still_003.2.png` dan seterusnya (format nama `still_%05.1f.png`).
2. Read setiap PNG dan periksa:
   - objek utama utuh di dalam bingkai aman (tidak terpotong tepi atau tertutup takarir di bawah);
   - teks terbaca (ukuran cukup, kontras cukup, tidak tumpang-tindih);
   - hanya satu fokus utama di adegan;
   - warna konsisten dengan adegan sebelum/sesudah;
   - layer 3D tampil (bukan kotak abu-abu pengganti).
3. Bila ada masalah, perbaiki lalu ulangi. Maksimal tiga putaran; bila masih bermasalah, laporkan apa yang belum beres.
4. Dalam jawaban, sebut detik yang sebaiknya dilihat manusia di monitor oputmaze.

Jangan merender video penuh untuk QA; still jauh lebih cepat.
