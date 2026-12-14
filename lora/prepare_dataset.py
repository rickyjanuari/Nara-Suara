#!/usr/bin/env python3
"""Prepare a clean VoxCPM2 LoRA dataset from raw voice recordings.

Usage:
  ~/voxcpm-ricky/ane-env/bin/python prepare_dataset.py \
      --input ~/voxcpm-ricky/lora-raw \
      --output ~/voxcpm-ricky/lora-dataset \
      --lang id

What it does:
  1. Converts all .wav/.mp3/.m4a files in --input to 24kHz mono WAV (-16 LUFS).
  2. Splits audio on natural silences into 3–12 second clips (ideal for LoRA).
  3. Transcribes each clip locally with mlx-whisper (Whisper base).
  4. Writes metadata.jsonl + dataset.zip ready to upload to Google Colab.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

FFMPEG = shutil.which("ffmpeg") or "/opt/homebrew/bin/ffmpeg"
AUDIO_EXTS = {".wav", ".mp3", ".m4a", ".flac", ".ogg", ".aac"}


def run(cmd):
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"Command failed: {' '.join(cmd)}\n{res.stderr[-400:]}")
    return res


def detect_silences(wav_path, noise_db=-35, min_dur=0.45):
    res = subprocess.run(
        [
            FFMPEG, "-i", str(wav_path),
            "-af", f"silencedetect=noise={noise_db}dB:d={min_dur}",
            "-f", "null", "-",
        ],
        capture_output=True, text=True,
    )
    starts, ends = [], []
    for line in res.stderr.splitlines():
        m1 = re.search(r"silence_start:\s*([\d.]+)", line)
        m2 = re.search(r"silence_end:\s*([\d.]+)", line)
        if m1:
            starts.append(float(m1.group(1)))
        if m2:
            ends.append(float(m2.group(1)))
    return starts, ends


def probe_duration(path):
    res = subprocess.run(
        [FFMPEG, "-i", str(path), "-f", "null", "-"],
        capture_output=True, text=True,
    )
    m = re.search(r"Duration:\s*(\d+):(\d+):([\d.]+)", res.stderr)
    if not m:
        return 0.0
    return int(m.group(1)) * 3600 + int(m.group(2)) * 60 + float(m.group(3))


def build_segments(total_dur, sil_starts, sil_ends, min_s=3.0, max_s=12.0):
    """Build speech segments between silences, merging short ones and splitting long ones."""
    cuts = [0.0]
    for s, e in zip(sil_starts, sil_ends):
        mid = (s + e) / 2.0
        if mid - cuts[-1] >= min_s:
            cuts.append(mid)
    if total_dur - cuts[-1] >= 1.5:
        cuts.append(total_dur)

    segs = []
    for a, b in zip(cuts[:-1], cuts[1:]):
        while b - a > max_s:
            segs.append((a, a + max_s))
            a += max_s
        if b - a >= min_s:
            segs.append((a, b))
    return segs


def main():
    ap = argparse.ArgumentParser(description="Prepare VoxCPM2 LoRA voice dataset.")
    ap.add_argument("--input", required=True, help="Folder containing raw voice recordings")
    ap.add_argument("--output", required=True, help="Output folder for dataset + dataset.zip")
    ap.add_argument("--lang", default="id", help="Whisper language code (id, en, etc.)")
    ap.add_argument("--whisper-model", default="mlx-community/whisper-base-mlx")
    args = ap.parse_args()

    in_dir = Path(args.input).expanduser()
    out_dir = Path(args.output).expanduser()
    wavs_dir = out_dir / "wavs"
    tmp_dir = out_dir / "_tmp"
    wavs_dir.mkdir(parents=True, exist_ok=True)
    tmp_dir.mkdir(parents=True, exist_ok=True)

    files = sorted(p for p in in_dir.iterdir() if p.is_file() and p.suffix.lower() in AUDIO_EXTS)
    if not files:
        sys.exit(f"Tidak ada file audio ditemukan di {in_dir}")

    print(f"Ditemukan {len(files)} file audio. Memotong menjadi klip 3–12 detik…")
    clip_paths = []
    idx = 1
    for src in files:
        norm = tmp_dir / f"norm_{src.stem}.wav"
        run([
            FFMPEG, "-y", "-v", "error", "-i", str(src),
            "-af", "loudnorm=I=-16:TP=-1.5:LRA=11",
            "-ar", "24000", "-ac", "1", str(norm),
        ])
        dur = probe_duration(norm)
        s_starts, s_ends = detect_silences(norm)
        segs = build_segments(dur, s_starts, s_ends)
        for a, b in segs:
            dst = wavs_dir / f"{idx:04d}.wav"
            run([
                FFMPEG, "-y", "-v", "error",
                "-ss", f"{a:.3f}", "-to", f"{b:.3f}",
                "-i", str(norm), "-ar", "24000", "-ac", "1", str(dst),
            ])
            clip_paths.append(dst)
            idx += 1

    shutil.rmtree(tmp_dir, ignore_errors=True)
    print(f"Total {len(clip_paths)} klip siap. Menjalankan transkrip lokal (mlx-whisper)…")

    import mlx_whisper

    meta_path = out_dir / "metadata.jsonl"
    kept = 0
    with open(meta_path, "w", encoding="utf-8") as mf:
        for i, cp in enumerate(clip_paths, 1):
            res = mlx_whisper.transcribe(
                str(cp),
                path_or_hf_repo=args.whisper_model,
                language=args.lang,
            )
            text = (res.get("text") or "").strip()
            if len(text) < 4:
                cp.unlink(missing_ok=True)
                continue
            mf.write(json.dumps({"audio": f"wavs/{cp.name}", "text": text}, ensure_ascii=False) + "\n")
            kept += 1
            if i % 10 == 0 or i == len(clip_paths):
                print(f"  [{i}/{len(clip_paths)}] {cp.name}: {text[:60]}")

    zip_path = out_dir / "dataset.zip"
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        zf.write(meta_path, "metadata.jsonl")
        for cp in sorted(wavs_dir.glob("*.wav")):
            zf.write(cp, f"wavs/{cp.name}")

    print(f"\nSelesai! {kept} klip + metadata.jsonl tersimpan di:\n  {zip_path}")
    print("Langkah berikutnya: upload dataset.zip ke Google Colab dan jalankan train_voxcpm2_lora.ipynb.")


if __name__ == "__main__":
    main()
