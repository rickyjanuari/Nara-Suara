#!/usr/bin/env python3
"""Persistent VoxCPM2 worker for the NaraSuara desktop app.

Protocol: JSON lines on stdin (requests) and stdout (events).
Library chatter is redirected to stderr so stdout stays pure JSON.

Requests:
  {"text":..., "mode":"clone|ultimate|design", "control":..., "out":path,
   "ref":optional ref wav path, "prompt_text":optional transcript}
  {"type":"segments", "mode":"clone", "out_dir":path,
   "segments":[{"text":..., "control":..., "ref":..., "prompt_text":...}]}
"""
import json
import os
import re
import sys
import time
import traceback

BASE = os.environ.get("NARASUARA_DATA_DIR") or os.path.expanduser("~/voxcpm-ricky")
DEFAULT_REF = os.path.join(BASE, "voices", "utama", "ref.wav")
DEFAULT_TRANSCRIPT = None
MAX_CHUNK = 200

_real_stdout = os.fdopen(os.dup(1), "w", buffering=1)
os.dup2(2, 1)  # library prints -> stderr, stdout stays pure JSON


def emit(obj):
    _real_stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    _real_stdout.flush()


_model = None


def load_model():
    global _model
    if _model is not None:
        return _model
    emit({"type": "status", "msg": "Memuat model VoxCPM2… (generate pertama ±1–2 menit)"})
    t0 = time.time()
    import torch  # noqa: F401
    from voxcpm import VoxCPM

    _model = VoxCPM.from_pretrained(
        "openbmb/VoxCPM2", load_denoiser=False, optimize=False, device="mps"
    )
    emit({"type": "status", "msg": f"Model siap ({time.time() - t0:.0f} detik)."})
    return _model


def split_chunks(text):
    text = re.sub(r"\s+", " ", text).strip()
    if len(text) <= MAX_CHUNK:
        return [text]
    sentences = re.split(r"(?<=[.!?…])\s+", text)
    chunks, cur = [], ""
    for s in sentences:
        while len(s) > MAX_CHUNK:
            cut = s.rfind(",", 0, MAX_CHUNK)
            if cut < MAX_CHUNK // 2:
                cut = s.rfind(" ", 0, MAX_CHUNK)
            if cut <= 0:
                cut = MAX_CHUNK
            piece, s = s[:cut].strip(), s[cut:].strip()
            if cur:
                chunks.append(cur)
                cur = ""
            chunks.append(piece)
        if cur and len(cur) + 1 + len(s) > MAX_CHUNK:
            chunks.append(cur)
            cur = s
        else:
            cur = f"{cur} {s}".strip()
    if cur:
        chunks.append(cur)
    return [c for c in chunks if c]


def gen_audio(model, text, mode, control, ref, prompt_text, seed_base=42,
              scene=None, total_scenes=None):
    """Generate one segment (with sentence chunking). Returns (audio, sr)."""
    import numpy as np
    import torch

    sr = model.tts_model.sample_rate
    chunks = split_chunks(text)
    total = len(chunks)
    parts = []
    silence = np.zeros(int(sr * 0.25), dtype=np.float32)
    ref = ref or DEFAULT_REF
    for i, chunk in enumerate(chunks, 1):
        ev = {"type": "progress", "chunk": i, "total": total}
        if scene is not None:
            ev.update({"scene": scene, "total_scenes": total_scenes})
            emit(ev)
            emit({"type": "status",
                  "msg": f"Generate scene {scene} dari {total_scenes}"
                         + (f", bagian {i} dari {total}…" if total > 1 else "…")})
        else:
            emit(ev)
            emit({"type": "status", "msg": f"Generate bagian {i} dari {total}…"})
        torch.manual_seed(seed_base + i)
        kw = {}
        gen_text = chunk
        if mode == "design":
            desc = control or "Suara pria Indonesia dewasa, hangat dan jelas"
            gen_text = f"({desc}){chunk}"
        elif mode == "ultimate" and (prompt_text or ref == DEFAULT_REF):
            kw = {"reference_wav_path": ref, "prompt_wav_path": ref,
                  "prompt_text": prompt_text or DEFAULT_TRANSCRIPT}
            if control:
                gen_text = f"({control}){chunk}"
        else:  # clone (also ultimate without transcript falls back here)
            kw = {"reference_wav_path": ref}
            if control:
                gen_text = f"({control}){chunk}"
        wav = model.generate(text=gen_text, cfg_value=2.0,
                             inference_timesteps=10, **kw)
        parts.append(np.asarray(wav, dtype=np.float32))
        if i < total:
            parts.append(silence)
    audio = np.concatenate(parts) if len(parts) > 1 else parts[0]
    return audio, sr


def srt_time(sec):
    ms = int(round(sec * 1000))
    h, ms = divmod(ms, 3600000)
    m, ms = divmod(ms, 60000)
    s, ms = divmod(ms, 1000)
    return f"{h:02d}:{m:02d}:{s:02d},{ms:03d}"


def handle_single(req):
    import soundfile as sf

    text = (req.get("text") or "").strip()
    out = req.get("out")
    if not text:
        raise ValueError("Teks kosong.")
    if not out:
        raise ValueError("Path output tidak diberikan.")
    model = load_model()
    audio, sr = gen_audio(model, text, req.get("mode") or "clone",
                          (req.get("control") or "").strip(),
                          req.get("ref"), req.get("prompt_text"))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    sf.write(out, audio, sr)
    emit({"type": "done", "id": req.get("id"), "out": out,
          "duration_s": round(len(audio) / sr, 2)})


def handle_segments(req):
    import numpy as np
    import soundfile as sf

    segments = req.get("segments") or []
    out_dir = req.get("out_dir")
    mode = req.get("mode") or "clone"
    if not segments:
        raise ValueError("Tidak ada scene untuk di-generate.")
    if not out_dir:
        raise ValueError("Folder output tidak diberikan.")
    os.makedirs(out_dir, exist_ok=True)
    model = load_model()
    sr = model.tts_model.sample_rate
    gap = np.zeros(int(sr * 0.35), dtype=np.float32)

    scene_infos, parts, cues = [], [], []
    offset = 0.0
    for idx, seg in enumerate(segments, 1):
        text = (seg.get("text") or "").strip()
        if not text:
            raise ValueError(f"Scene {idx} kosong.")
        audio, _ = gen_audio(model, text, mode,
                             (seg.get("control") or "").strip(),
                             seg.get("ref"), seg.get("prompt_text"),
                             seed_base=42 + idx * 100,
                             scene=idx, total_scenes=len(segments))
        fname = f"scene-{idx:02d}.wav"
        sf.write(os.path.join(out_dir, fname), audio, sr)
        dur = len(audio) / sr
        scene_infos.append({"file": fname, "duration_s": round(dur, 2)})
        cues.append((offset, offset + dur, text))
        offset += dur + 0.35
        parts.append(audio)
        if idx < len(segments):
            parts.append(gap)

    full = np.concatenate(parts) if len(parts) > 1 else parts[0]
    full_path = os.path.join(out_dir, "full.wav")
    sf.write(full_path, full, sr)
    with open(os.path.join(out_dir, "naskah.srt"), "w", encoding="utf-8") as f:
        for i, (a, b, text) in enumerate(cues, 1):
            f.write(f"{i}\n{srt_time(a)} --> {srt_time(b)}\n{text}\n\n")
    emit({"type": "done", "id": req.get("id"), "out": full_path,
          "out_dir": out_dir, "scenes": scene_infos,
          "duration_s": round(len(full) / sr, 2)})


def main():
    emit({"type": "status", "msg": "Worker siap. Model dimuat saat generate pertama."})
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except Exception:
            emit({"type": "error", "msg": "Permintaan tidak valid (bukan JSON)."})
            continue
        try:
            if req.get("type") == "segments":
                handle_segments(req)
            else:
                handle_single(req)
        except Exception as e:
            traceback.print_exc(file=sys.stderr)
            emit({"type": "error", "id": req.get("id"),
                  "msg": f"Gagal generate: {e}"})


if __name__ == "__main__":
    main()
