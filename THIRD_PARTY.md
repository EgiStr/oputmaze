# Komponen pihak ketiga / Third-party components

Paket rilis oputmaze menyertakan program dan skill berikut. Masing-masing tetap memakai lisensinya sendiri.

| Komponen | Peran | Lisensi | Sumber |
|---|---|---|---|
| Jolteon | render 3D (`bin/jolteon.exe`), skill `plugin/skills/jolteon` | GPL-3.0 | https://github.com/wrong-nebula/jolteon |
| Sculta | modeling 3D (`bin/sculta.exe`), skill `plugin/skills/sculta` | GPL-3.0-or-later | https://github.com/wrong-nebula/sculta |
| BoneDry | rig dan animasi 3D (`bin/bonedry.exe`), skill `plugin/skills/bonedry` | MIT / Apache-2.0 | https://github.com/wrong-nebula/bonedry |
| egui / eframe | antarmuka | MIT / Apache-2.0 | https://github.com/emilk/egui |
| rodio, gltf, image, serde, dll. | pustaka Rust (lihat `Cargo.lock`) | MIT / Apache-2.0 dan sejenisnya | crates.io |
| Inter (Regular, Medium, SemiBold) | huruf antarmuka | SIL OFL 1.1 (`assets/fonts/Inter-LICENSE.txt`) | https://github.com/rsms/inter |
| Font Ubuntu, Hack, Noto Emoji, emoji-icon-font | huruf antarmuka (bawaan egui) | Ubuntu Font Licence, MIT, OFL | lewat epaint_default_fonts |

Program yang **tidak** disertakan dan dipasang terpisah oleh pengguna: Python + pycairo + Pillow + numpy, ffmpeg, Node.js, dan Claude Code. oputmaze menjalankan program `claude` milik pengguna apa adanya dan tidak pernah memegang kredensialnya.
