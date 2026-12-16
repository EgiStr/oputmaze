---
name: timing-kamera
description: Menggeser timing adegan, stiker, teks, dan animasi, serta mengatur gerak kamera Cam([(t, zoom, x, y)]) pada skrip video pycairo Ngulik, selalu dengan jangkar kata narasi. Pakai saat oputmaze mengirim usulan geser/seret dari timeline atau permintaan "lebih cepat/lambat", "zoom", "geser kamera".
---

# Timing dan kamera

## Timing selalu ikut narasi

- Waktu ditulis sebagai `S(i)`, `Wd(i, "kata")`, atau `Wd(i, "kata") + 0.2`, bukan detik mentah. Narasi bisa direkam ulang; jangkar kata membuat video tetap sinkron.
- Usulan dari timeline datang dalam detik (mis. "stiker 'Na⁺' muncul 4.10 → 3.70 dtk"). Cari kata narasi terdekat dengan detik baru di daftar kata di konteks (atau di `words_final.json`), lalu tulis `Wd(i, "kata") + selisih_kecil`. Selisih lebih dari ±0.4 dtk tandanya salah memilih kata.
- Awal adegan ditentukan `SCENES` (indeks kalimat). Menggeser awal adegan = mengubah indeks kalimat, atau (bila harus di tengah kalimat) menambahkan offset kata sesuai pola skrip. Jangan merusak urutan `SCENES`.
- Durasi animasi masuk: 0.3–0.6 dtk. Jeda antar elemen baru minimal 0.25 dtk.

## Kamera

- `Cam([(t, zoom, x, y), ...])`: `zoom` 1.0 = bingkai penuh; `x, y` = titik di koordinat adegan yang berada di tengah layar.
- Gerak harus pelan: perubahan zoom ≤ 0.25 per adegan, geser ≤ 200 px per 2 dtk. Tidak ada goyang atau zoom cepat.
- Kunci pertama di `a` (awal adegan). Kunci berikutnya dijangkar ke kata yang dibicarakan ("zoom ke batu saat kata 'mineral'").
- Untuk menyorot satu objek: zoom 1.15–1.3 dengan pusat di objek itu, tetap jaga objek di dalam bingkai aman.
- Usulan seret kunci kamera dari timeline: ubah nilai `t` (via jangkar kata), `zoom`, atau `x, y` sesuai usulan saja.

## Cek

Ambil still di awal adegan, di setiap kunci kamera, dan 0.1 dtk sebelum adegan berikutnya (skill `qa-frame`). Pastikan objek tidak terpotong dan teks tidak bertabrakan dengan takarir.
