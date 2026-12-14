# NaraSuara

**Studio clone suara lokal untuk Mac** — text-to-speech dan clone suara
VoxCPM2 yang berjalan 100% lokal di Apple Silicon, tanpa internet, tanpa
langganan. Untuk narasi video, dialog multi-suara, dan naskah per scene
lengkap dengan file per-scene + subtitle SRT.

> English summary: NaraSuara is a lightweight Tauri/Rust macOS app for local
> VoxCPM2 voice cloning on Apple Silicon. Three engines: Apple Neural Engine
> (fastest, macOS 27), Rust/Metal, and PyTorch (max quality). Script mode
> with per-scene styles/speakers, Indonesian/English number normalization,
> voice library, and idle worker auto-unload to save RAM. UI is Indonesian.

<!-- Screenshot: tambahkan docs/screenshot.png lalu tautkan di sini. -->

## Fitur

- **Teks Biasa** — tempel teks, pilih suara + gaya bicara, generate, dengar.
- **Naskah Video** — naskah dibagi per scene; tiap scene bisa beda gaya dan
  beda pembicara (dialog). Angka dinormalisasi otomatis jadi kata
  (`Rp30.000.000` → "tiga puluh juta rupiah", juga Bahasa Inggris).
  Output: `full.wav` + `scene-01.wav…` + `naskah.srt`.
- **Profil Channel** — Umum, Mental Dagang, Cerita & Horor, Edukasi,
  English Narration, masing-masing dengan gaya bawaan + contoh naskah.
- **Kelola Suara** — pustaka suara lokal; tambah rekaman referensi
  (mp3/wav/m4a, ideal 10–30 detik) + transkrip opsional untuk mode Ultimate.
- **Hemat RAM** — worker otomatis dimatikan setelah 10 menit idle
  (`SUARA_IDLE_UNLOAD_SECS`, default `600`, `0` = nonaktif).
- Pintasan **⌘+Enter** untuk generate. Status bar menampilkan engine dan
  keadaan worker.

## Engine

| Engine | Kecepatan (M2 Pro) | Syarat |
|---|---|---|
| Tercepat · ANE | ±0,8× durasi audio | macOS 27, Apple Silicon |
| Cepat · Rust/Metal | ±1,5× durasi audio | macOS 14+, Apple Silicon |
| Kualitas Maksimum · PyTorch | ±13× durasi audio | macOS 14+, Apple Silicon |

Angka adalah RTF terukur di MacBook Pro M2 Pro 16 GB; chip lebih baru lebih
cepat. Jangan generate dari dua tempat bersamaan — dua model termuat
sekaligus bisa membuat swap membengkak.

## Syarat

- Mac Apple Silicon (M1 atau lebih baru), RAM 16 GB disarankan.
- Engine ANE: macOS 27. Engine lain: macOS 14+.
- Python 3.12 (`brew install python@3.12`), ffmpeg (`brew install ffmpeg`)
  untuk konversi rekaman referensi.
- Disk kosong ±6–10 GB untuk model engine yang dipilih.

## Install

### 1. Aplikasi

Unduh `NaraSuara.app` dari Releases (bila tersedia), pindahkan ke
`~/Applications`, lalu buka. Build saat ini ad-hoc signed dan belum
dinotarisasi: bila Gatekeeper memblokir, klik kanan app → **Open**, atau:

```bash
xattr -dr com.apple.quarantine ~/Applications/NaraSuara.app
```

### 2. Engine (sekali saja)

```bash
git clone <repo-ini> narasuara && cd narasuara
scripts/setup.sh --engine ane     # tercepat, macOS 27
# atau: scripts/setup.sh --engine fast     (Rust/Metal)
# atau: scripts/setup.sh --engine all      (semua engine)
scripts/setup.sh --dry-run        # lihat dulu tanpa menjalankan
```

Script bersifat idempotent (aman dijalankan ulang, tidak menimpa worker
yang sudah ada). Model terunduh otomatis saat generate pertama
(ANE ±4 GB subset chip kamu; Rust/Metal 8-bit ±3,2 GB).

### 3. Suara pertama

Buka NaraSuara → tab **Kelola Suara** → tambah rekaman referensi
10–30 detik yang bersih, satu orang, plus transkrip persisnya bila ingin
mode Ultimate. Lalu generate dari tab Teks Biasa atau Naskah Video.

> **Izin suara:** clone hanya suara milikmu sendiri atau suara orang lain
> yang memberi izin eksplisit. Jangan gunakan untuk meniru orang tanpa izin.

## Folder data

Default `~/voxcpm-ricky` (nama legacy dari pengembangan awal; bisa diganti
lewat env `NARASUARA_DATA_DIR`):

```
~/voxcpm-ricky/
  ane-env/        venv engine ANE        bin/voxcpm   binary engine Rust
  .venv/          venv engine PyTorch    voices/      pustaka suara
  ane_worker.py   worker ANE             outputs/     hasil generate
  worker.py       worker PyTorch
```

## Build dari source

```bash
export PATH=/opt/homebrew/bin:$HOME/.cargo/bin:$PATH
npm install
npx tauri build --bundles app
cp -R "src-tauri/target/release/bundle/macos/NaraSuara.app" ~/Applications/
```

Butuh Node, Rust stable, dan Xcode Command Line Tools. Engine Cepat
(voxcpm-rs) juga butuh Metal Toolchain:
`xcodebuild -downloadComponent MetalToolchain`.

## Troubleshooting

- **Gatekeeper memblokir** — lihat perintah `xattr` di atas.
- **Engine tidak ditemukan** — jalankan `scripts/setup.sh` untuk engine itu,
  pastikan folder data tidak terhapus.
- **Generate sangat lambat / swap besar** — pastikan tidak ada generate lain
  berjalan bersamaan; tutup app berat; worker idle akan auto-unload sendiri.
- **Suara kurang mirip** — pakai rekaman referensi 10–30 detik yang bersih
  dan transkrip persis (mode Ultimate), atau coba engine Kualitas Maksimum.

## Uninstall

```bash
rm -rf ~/Applications/NaraSuara.app
rm -rf ~/voxcpm-ricky ~/Library/Caches/tinkerbox-ane   # data + model, hati-hati: suara & hasil ikut terhapus
```

## Kredit & lisensi

Kode aplikasi NaraSuara: **MIT** (lihat `LICENSE`), © 2026 Ricky Januari.
Model dan engine adalah proyek terpisah dengan lisensinya masing-masing dan
**tidak** dibundel di repo ini:

- [VoxCPM2](https://github.com/OpenBMB/VoxCPM) — OpenBMB, Apache-2.0.
- [voxcpm-rs](https://github.com/tyrchen/voxcpm-rs) — Rust/Metal engine, MIT;
  bobot `mlx-community/VoxCPM2-8bit` dari Hugging Face.
- [tinkerbox-ane](https://github.com/WeGoToMars/tinkerbox) + konversi model
  ANE `wegotomars/VoxCPM2-CoreAI-ANE` — lihat lisensi di repo masing-masing.
