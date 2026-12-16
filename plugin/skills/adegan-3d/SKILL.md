---
name: adegan-3d
description: Menambah atau mengubah layer 3D di video oputmaze - model benda dengan Sculta (.sculta), rig dan animasi dengan BoneDry (.bd), render per frame dengan Jolteon lewat oputmaze render3d, lalu ditempel ke adegan 2D dengan opm.model3d. Pakai untuk permintaan 3D, benda yang dibelah, objek berputar, atau saat konteks berisi Model 3D.
---

# Layer 3D di oputmaze

Rantai: **Sculta** (bentuk) → **BoneDry** (rig/animasi, opsional) → **Jolteon** (render) → `opm.model3d` (tempel ke adegan pycairo). oputmaze mengurus pose animasi per frame, kamera tetap, dan cache.

## Gaya 3D Ngulik

- Hanya benda fisik nyata (BTS, HP, kartu SIM, server, kabel), close-up satu benda, boleh dibelah untuk memperlihatkan isinya.
- Bukan diorama balok atau kota mini. Itu terasa "AI slop".
- Material sederhana dan bersih, warna dari palet episode. Latar transparan; latar dan teks tetap digambar 2D.

## Model dengan Sculta

Berkas di `3d/nama.sculta` (lihat skill `sculta` untuk bahasa lengkap; `sculta spec` mencetak referensi singkat).
```
kristal = box(1.0, 1.0, 1.0)
  | mat("salt", color=(0.93, 0.95, 0.98), roughness=0.35)
```
Cek: `oputmaze render3d --in 3d/kristal.sculta --out .oputmaze/qa/kristal.png --res 512x512 --az 30 --el 20`, lalu Read PNG-nya. Bila `sculta` tidak ada di PATH, oputmaze memakai `npx -y -p sculta-3d sculta`.

## Animasi dengan BoneDry

Berkas `3d/nama.bd` (lihat skill `bonedry`; `bonedry spec`). Contoh siklus jalan:
```
rig = biped_rig("hero", res=36, stiffness=0.55, cor=true, mode="cor")
clip = rig | animate(name="walk", duration=1.0, fps=30, loop=true) | walk_cycle(speed=1.35, stride=0.68)
```
`--t` pada `render3d` (atau `anim=` pada `opm.model3d`) memilih detik animasi; animasi berulang otomatis.

## Menempel ke adegan

```python
if opm:
    opm.model3d(c, "3d/bts.sculta", 540, 900, 700, 700, az=20 + 15 * prog(t, a, a + 4), el=12, anim=t - a)
```
- `x, y` = pusat, `w, h` = ukuran di koordinat adegan. `az` bisa dianimasikan pelan (≤ 30° per adegan).
- `mode="fast"` untuk kerja; `mode="pt"` hanya untuk render akhir bila manusia minta kualitas lebih (jauh lebih lambat).
- Bila render gagal, `opm` menggambar kotak abu-abu bertuliskan nama model dan menulis galat di stderr. Baca galatnya, perbaiki berkas model.

## Cek

Selalu cek dua hal: still model sendirian (`oputmaze render3d`) dan still adegan (skill `qa-frame`) di dua atau tiga titik waktu agar gerak/animasi terlihat benar.
