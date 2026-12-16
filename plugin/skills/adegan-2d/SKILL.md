---
name: adegan-2d
description: Menyunting adegan video 2D pycairo bergaya Ngulik (fungsi sc_xxx(c, t, a), daftar SCENES, komponen gambar). Pakai untuk empat edit utama dari oputmaze - ganti ilustrasi, ubah konsep adegan, tambah/hapus adegan, ganti komponen - dan untuk membuat komponen gambar baru.
---

# Adegan 2D (pycairo)

## Anatomi skrip episode

- `W, H, FPS = 1080, 1920, 30`. Video vertikal.
- `K = Clock(WORDS)`; `S(i)` = detik mulai kalimat i; `Wd(i, "kata")` = detik kata itu diucapkan; `K.end` = akhir narasi.
- Komponen: fungsi gambar biasa, mis. `rock(c, x, y, s=1.0, minerals=0.0, t=0.0)`. Docstring satu baris menjelaskan isinya (oputmaze menampilkannya di panel Komponen).
- Adegan: `def sc_xxx(c, t, a):` dengan `t` = waktu global, `a` = detik adegan mulai. Di dalamnya: kamera `cam = Cam([...])`, `cam.apply(c, t)`, lalu komponen dengan animasi dari `prog(t, t0, t1)` / `sp(...)` / easing.
- `SCENES = [(indeks_kalimat_awal, sc_xxx, "transisi"), ...]` urut waktu. Transisi: `"wipe"`, `"pop"`, `"cut"` (lihat yang dipakai skrip).
- `draw_frame(t)` memilih adegan dan menggabungkan transisi; jangan diubah kecuali diminta.

## Empat edit utama

1. **Ganti ilustrasi** (layer/komponen dipilih): ubah fungsi komponen yang ditunjuk tumpukan panggilan, atau ganti panggilan di adegan dengan komponen lain. Bila komponen dipakai di banyak adegan dan permintaan hanya untuk satu adegan, buat varian (`rock_retak(...)`) daripada mengubah aslinya.
2. **Geser timing**: lihat skill `timing-kamera`. Waktu selalu dijangkar ke kata.
3. **Gerak kamera**: lihat skill `timing-kamera`.
4. **Ubah konsep**: tulis ulang isi satu `sc_xxx` (bukan berkas utuh). Tetap satu objek utama per adegan, kamera pelan, dan teks besar yang terbaca di HP. Bila konsep butuh adegan baru, tambahkan fungsi baru dan sisipkan di `SCENES` pada kalimat yang tepat.

## Aturan gambar

- Satu adegan = satu objek/gagasan utama di tengah bingkai aman (x 40–1040, y 300–1480). Area bawah dipakai takarir.
- Bentuk sederhana, isian datar, garis tepi gelap tebal (gaya kartun penjelas). Tidak ada gaya blueprint/garis biru teknis.
- Ukuran teks di layar minimal 44 px; label maksimal ~4 kata.
- Gerak: masuk dengan easing (`out_cubic`), tidak ada yang muncul mendadak kecuali transisi `pop`.
- Warna dari palet yang sudah didefinisikan di skrip/mini (jangan menambah warna acak).
- Bungkus objek penting dengan `opm.layer(c, "nama")` bila `opm` ada, agar manusia bisa mengekliknya dengan nama yang jelas.

## Membuat komponen baru

```python
def antena(c, x, y, s=1.0, t=0.0, a=1.0):
    """antena BTS dengan gelombang berdenyut"""
    if s <= 0:
        return
    c.save(); c.translate(x, y); c.scale(s, s)
    ...
    c.restore()
```
Parameter pertama selalu `c, x, y, s`; sisanya kata kunci dengan nilai bawaan, supaya oputmaze bisa menggambarnya sendirian (solo) di panel Komponen.

Setelah menyunting, wajib cek still (skill `qa-frame`).
