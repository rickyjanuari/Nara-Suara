# Fine-Tune LoRA Suara Sendiri untuk NaraSuara

Kalau kamu ingin hasil clone **97–99% identik** dengan suaramu sendiri (tanpa rasa robot), lakukan fine-tuning LoRA **sekali saja** (±15–20 menit di Google Colab GPU), lalu jalankan bobot LoRA-nya **100% lokal di Mac kamu selamanya**.

## Langkah 1 — Rekam 10–15 menit suaramu
- Rekam di ruangan tenang, bicara dengan intonasi natural (seperti bikin video YouTube/podcast).
- Simpan file rekaman (`.wav`, `.mp3`, atau `.m4a`) ke folder:
  ```bash
  mkdir -p ~/voxcpm-ricky/lora-raw
  ```

## Langkah 2 — Potong & transkrip otomatis di Mac (100% lokal)
Jalankan script ini — otomatis memotong rekaman menjadi klip 3–12 detik, normalisasi `-16 LUFS`, transkrip memakai `mlx-whisper`, dan membungkusnya jadi `dataset.zip`:

```bash
~/voxcpm-ricky/ane-env/bin/python lora/prepare_dataset.py \
  --input ~/voxcpm-ricky/lora-raw \
  --output ~/voxcpm-ricky/lora-dataset \
  --lang id
```

*(Opsional: cek sekilas `~/voxcpm-ricky/lora-dataset/metadata.jsonl` dan perbaiki jika ada salah eja).*

## Langkah 3 — Training LoRA di Google Colab (±15–20 menit)
1. Buka `lora/train_voxcpm2_lora.ipynb` di [Google Colab](https://colab.research.google.com/).
2. Pilih **Runtime → Change runtime type → T4 GPU** (atau L4).
3. Jalankan semua cell dan upload `~/voxcpm-ricky/lora-dataset/dataset.zip`.
4. Setelah selesai, unduh `narasuara_lora.zip`.

## Langkah 4 — Pasang di Mac kamu (otomatis terdeteksi NaraSuara)
Ekstrak `narasuara_lora.zip` ke folder:
```bash
mkdir -p ~/voxcpm-ricky/lora
unzip ~/Downloads/narasuara_lora.zip -d ~/voxcpm-ricky/lora
```
Saat kamu memilih **Engine PyTorch** di NaraSuara, `worker.py` otomatis mendeteksi dan memuat bobot LoRA dari `~/voxcpm-ricky/lora/`!
