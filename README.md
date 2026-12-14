# NaraSuara

**Studio clone suara lokal untuk Mac** — text-to-speech dan clone suara
VoxCPM2 yang berjalan 100% lokal di Apple Silicon, tanpa langganan. Untuk
narasi video, dialog multi-suara, dan naskah per scene lengkap dengan file
per-scene + subtitle SRT.

> **Soal "lokal":** clone suara dan semua engine TTS berjalan sepenuhnya di
> Mac kamu — audio dan sampel suara tidak pernah dikirim ke mana pun.
> Satu-satunya fitur opsional yang bisa memakai internet adalah **AI Poles
> Teks**: provider cloud (agy/gemini/claude/codex) mengirim *teks* yang
> dipoles ke layanan mereka, dan app meminta persetujuanmu sekali sebelum
> pengiriman pertama. Pilih **Ollama** untuk AI Poles Teks 100% offline.

> English summary: NaraSuara is a lightweight Tauri/Rust macOS app for local
> VoxCPM2 voice cloning on Apple Silicon. Three engines: Apple Neural Engine
> (fastest, macOS 27), Rust/Metal, and PyTorch (max quality). Script mode
> with per-scene styles/speakers, per-scene regeneration, pronunciation
> dictionary, batch queue with macOS notifications, script templates, custom
> channel profiles, import/export (MP3, -16 LUFS), background-music ducking,
> in-app voice recording with local Whisper auto-transcription, a localhost
> HTTP API for automation (e.g. Tayang Studio), Indonesian/English UI, and
> idle worker auto-unload to save RAM. Voice cloning is always local; the
> optional AI text-polish feature can use a cloud CLI (text only, one-time
> consent) or local Ollama for fully offline use.

![NaraSuara — mode Naskah Video, naskah per scene dengan engine ANE, Metal, dan PyTorch](docs/screenshot.png)

## Fitur

- **Teks Biasa** — tempel teks, pilih suara + gaya bicara, generate, dengar.
- **Naskah Video** — naskah dibagi per scene; tiap scene bisa beda gaya dan
  beda pembicara (dialog). Angka dinormalisasi otomatis jadi kata
  (`Rp30.000.000` → "tiga puluh juta rupiah", juga Bahasa Inggris).
  Output: `full.wav` + `scene-01.wav…` + `naskah.srt`.
- **Profil Channel** — Umum, Mental Dagang, Cerita & Horor, Edukasi,
  **Basa Sunda**, dan English Narration, masing-masing dengan chip preset
  gaya sekali klik + contoh naskah.
- **Mode Dialog Otomatis** — tulis `NamaSuara: teks` di Naskah Video untuk
  memetakan pembicara otomatis ke Pustaka Suara; output termasuk
  `naskah.srt` dan `naskah-shorts.srt` (4 kata/caption untuk Shorts/Reels).
- **Kelola Suara** — pustaka suara lokal; tambah/edit/putar rekaman referensi
  (mp3/wav/m4a, ideal 10–30 detik) dengan pembersih noise otomatis (`highpass`
  + `afftdn`) + transkrip opsional untuk mode Ultimate.
- **Kualitas, Kecepatan & Waveform** — pengaturan CFG, Inference Steps, jeda
  kalimat, fade-in/out 10 ms antar-chunk, waveform klik-untuk-seek, kecepatan
  `0.85×–1.25×` + potong hening otomatis, tombol **Tes 1 Kalimat**, dan
  **Cek Bacaan**.
- **Hemat RAM & Pintasan** — idle auto-unload 10 menit + tombol **Bebaskan
  RAM** sekali klik, auto-save draft, drag-and-drop `.txt`/`.md`/audio,
  backup/restore JSON, pencarian di Riwayat & Kamus, serta shortcut `⌘+1..7`,
  `⌘+Enter`, `Space`, dan `Esc`.
- **Generate ulang per scene** — perbaiki satu scene tanpa generate ulang
  semuanya; versi lama tersimpan sebagai `scene-XX.prev.wav`, `full.wav`
  dan SRT dibangun ulang otomatis.
- **Kamus pengucapan** — kata/frasa dibacakan sesuai tulisanmu di semua
  mode (nama, singkatan, istilah asing); import/export JSON.
- **Antrean batch** — banyak job diproses berurutan, tersimpan di
  `queue.json`, dilanjutkan setelah app dibuka lagi (job yang terputus
  dikembalikan ke antrean), notifikasi macOS tiap job selesai.
- **Template naskah** (Hook–Isi–CTA, Cerita, Edukasi, Review, Berita) dan
  **profil channel custom** yang bisa disimpan/dihapus.
- **Import naskah** `.txt`/`.md`; **export MP3** dan WAV ternormalisasi
  **−16 LUFS** (butuh ffmpeg).
- **Musik latar + ducking** — musik otomatis mengecil saat narasi bicara
  (ffmpeg sidechain), volume + fade bisa diatur, hasil `full-music.wav`.
- **Rekam suara di app** (izin Mikrofon macOS) + **auto-transkrip lokal**
  Whisper base (mlx-whisper, Bahasa Indonesia) untuk mode Ultimate.
- **API lokal** untuk Tayang Studio/otomasi (lihat di bawah).
- **UI Bahasa Indonesia / English**, pilihan bahasa di Pengaturan.
- **Dialog multi-pembicara** — halaman Dialog dengan pembicara tanpa batas,
  suara + gaya per baris, output satu audio + SRT; plus **generator dialog
  AI** dari topik (via AI Poles Teks di bawah).
- **AI Poles Teks (opsional)** — poles naskah jadi bahasa lisan natural
  (Indonesia, Basa Sunda dengan aturan fonetik eu/é, Jawa, English) sebelum
  dibacakan, via AI CLI yang sudah terpasang: **agy / gemini / claude /
  codex (cloud — teks dikirim ke layanan mereka, persetujuan ditanya
  sekali)** atau **Ollama (lokal/offline)**. Audio tidak pernah dikirim.
- **LoRA fine-tuning kit** (`lora/`) — siapkan dataset dari rekamanmu,
  latih adapter LoRA VoxCPM2 (notebook Colab + panduan di folder `lora/`),
  worker PyTorch memuatnya otomatis dari folder `lora/` di folder data.
- **Karaoke per kata** — timestamp tiap kata (mlx-whisper) jadi
  `karaoke.ass` (highlight `\k`, gaya Shorts 1080×1920, maks 4 kata/baris)
  + `karaoke-words.srt`, dari hasil Naskah atau Riwayat.
- **Tag akting** di teks: `[jeda 0,5]`/`[pause 0.5]` hening persis;
  `[bisik]` `[tekanan]` `[cepat]` `[lambat]` `[ceria]` `[serius]` gaya
  potongan berikutnya, `[normal]` reset. Tag tidak dibaca & tidak masuk SRT.
- **Timeline export** — `timeline.fcpxml` (klip per scene + marker, untuk
  DaVinci/Premiere) + `markers.csv` dari folder naskah.
- **Preset loudness** — YouTube/TikTok −14 LUFS, Podcast −16, Broadcast
  −23 (true peak −1 dBTP), di samping export MP3/WAV biasa. Export membawa
  metadata komentar asal-usul.
- **CLI + watch folder** — `~/voxcpm-ricky/bin/narasuara`
  (`health|voices|generate|naskah`, bicara ke API lokal; aktifkan API dulu,
  token dibaca otomatis dari settings). Watch folder (Pengaturan): lempar
  `.txt` ke `~/voxcpm-ricky/watch`, otomatis jadi naskah, file pindah ke
  `watch/done`, notifikasi saat selesai.
- **Batch CSV** — import `judul,teks,suara,gaya` (quoting penuh) ke antrean
  dengan pratinjau + validasi sebelum masuk.
- **Proyek per channel + versi naskah** — hasil bisa ditandai proyek,
  Riwayat difilter per proyek (hasil lama = Tanpa Proyek, file tidak
  dipindah); tiap generate naskah menyimpan snapshot versi (maks 50) yang
  bisa dipulihkan.
- **Catatan izin suara + provenance** — tiap suara mencatat pemilik,
  catatan izin/tanggal, sumber rekaman; tiap hasil generate menulis
  `provenance.json` (versi app, engine, slug suara, hash teks — bukan teks
  utuh). Ini catatan asal-usul, **bukan** watermark audio.
- **Model Manager** (Pengaturan) — ukuran tiap engine/model + total folder
  data; hapus komponen opsional dengan konfirmasi (ANE = engine default,
  konfirmasi ekstra; suara & hasil tidak bisa dihapus dari sini).
- **Cek update** — bandingkan versi dengan GitHub Releases; slug repo di
  Pengaturan (kosong selama belum dipublish — tidak ada klaim palsu).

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

Script bersifat idempotent (aman dijalankan ulang). Worker yang sudah ada
tetapi berbeda dari versi repo di-backup ke `.bak-<timestamp>` lalu
di-upgrade ke versi repo; worker yang sudah identik tidak disentuh. Model
terunduh otomatis saat generate pertama
(ANE ±4 GB subset chip kamu; Rust/Metal 8-bit ±3,2 GB).

### 3. Suara pertama

Buka NaraSuara → tab **Kelola Suara** → tambah rekaman referensi
10–30 detik yang bersih, satu orang, plus transkrip persisnya bila ingin
mode Ultimate. Lalu generate dari tab Teks Biasa atau Naskah Video.

> **Izin suara:** clone hanya suara milikmu sendiri atau suara orang lain
> yang memberi izin eksplisit. Jangan gunakan untuk meniru orang tanpa izin.

## API lokal

Aktifkan di **Pengaturan → API lokal** (mati secara bawaan, hanya
`127.0.0.1`, port bawaan 8790). Token dibuat otomatis dan ditampilkan di
Pengaturan; semua endpoint kecuali `/health` butuh header
`Authorization: Bearer <token>`.

```bash
curl http://127.0.0.1:8790/health
curl -H "Authorization: Bearer TOKEN" http://127.0.0.1:8790/voices
curl -H "Authorization: Bearer TOKEN" -H "Content-Type: application/json" \
  -d '{"text":"Halo dunia","voice":"utama","engine":"ane","mode":"clone"}' \
  http://127.0.0.1:8790/generate
curl -H "Authorization: Bearer TOKEN" -H "Content-Type: application/json" \
  -d '{"engine":"ane","scenes":[{"text":"Scene satu.","voice":"utama","control":"curious tone"},{"text":"Scene dua.","voice":"utama"}]}' \
  http://127.0.0.1:8790/naskah
```

Respons JSON berisi path file hasil (`out`, dan untuk naskah juga `out_dir`,
`scenes`, `duration_s`). Generate berjalan sinkron; request bersamaan
ditolak selama satu generate berjalan.

## Folder data

Default `~/voxcpm-ricky` (nama legacy dari pengembangan awal; bisa diganti
lewat env `NARASUARA_DATA_DIR`):

```
~/voxcpm-ricky/
  ane-env/        venv engine ANE        bin/voxcpm   binary engine Rust
  .venv/          venv engine PyTorch    voices/      pustaka suara
  ane_worker.py   worker ANE             outputs/     hasil generate
  worker.py       worker PyTorch         recordings/  rekaman suara dari app
  dictionary.json kamus pengucapan       queue.json   antrean batch
  profiles.json   profil custom          settings.json pengaturan + token API
  projects.json   proyek + versi naskah  watch/       watch folder (+ done/)
  bin/narasuara   CLI (API lokal)
```

## Build dari source

```bash
export PATH=/opt/homebrew/bin:$HOME/.cargo/bin:$PATH
npm install
npx tauri build --bundles app        # atau --bundles dmg untuk DMG rilis
cp -R "src-tauri/target/release/bundle/macos/NaraSuara.app" ~/Applications/
```

Butuh Node, Rust stable, dan Xcode Command Line Tools. Engine Cepat
(voxcpm-rs) juga butuh Metal Toolchain:
`xcodebuild -downloadComponent MetalToolchain`.

## Troubleshooting

- **Gatekeeper memblokir** — app/DMG ditandatangani ad-hoc (belum
  dinotarisasi Apple karena butuh Apple Developer ID), jadi macOS bisa
  memperingatkan saat pertama dibuka. Klik kanan → Open, atau perintah
  `xattr` di bagian Install.
- **Rekaman bisu / izin Mikrofon** — klik Rekam di Kelola Suara; bila
  macOS menampilkan prompt, klik **Allow**. Bila izin pernah ditolak,
  tombol **Buka Pengaturan Mikrofon** muncul di app — aktifkan NaraSuara
  di Pengaturan > Privasi & Keamanan > Mikrofon. Karena app
  ditandatangani ad-hoc, macOS bisa meminta izin lagi setelah update;
  bila prompt tidak muncul sama sekali, reset izin lalu rekam lagi:
  `tccutil reset Microphone com.rickyjanuari.narasuara`.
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
- [mlx-whisper](https://github.com/ml-explore/mlx-examples) — auto-transkrip
  lokal (model Whisper base), MIT; bobot model dari OpenAI (MIT).
- AI Poles Teks memakai CLI pihak ketiga pilihanmu sendiri (agy, Gemini
  CLI, Claude Code, Codex CLI, atau Ollama) — tunduk pada syarat layanan
  masing-masing; NaraSuara tidak membundelnya.
