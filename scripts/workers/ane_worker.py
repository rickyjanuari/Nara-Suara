#!/usr/bin/env python3
"""Persistent VoxCPM2 ANE worker for the NaraSuara desktop app.

Same JSON-lines protocol as worker.py (PyTorch), but inference runs on the
Apple Neural Engine via tinkerbox-ane (Core AI). Model loads once and stays
resident; voice clone prompts are cached per reference/mode.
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
_voice_cache = {}


def load_model():
    global _model
    if _model is not None:
        return _model
    emit({"type": "status", "msg": "Memuat model ANE… (generate pertama saja)"})
    t0 = time.time()
    import tinkerbox_ane

    _model = tinkerbox_ane.load("voxcpm2")
    emit({"type": "status", "msg": f"Model ANE siap ({time.time() - t0:.0f} detik)."})
    return _model


def voice_prompt(model, ref, mode, prompt_text):
    key = (ref, mode, prompt_text or "")
    if key not in _voice_cache:
        _voice_cache[key] = model.create_voice_clone_prompt(
            ref, prompt_text or None, mode=mode)
    return _voice_cache[key]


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
    import numpy as np

    sr = model.sampling_rate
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
                         + (f", bagian {i} dari {total}…" if total > 1 else "…")
                         + " (engine ANE)"})
        else:
            emit(ev)
            emit({"type": "status",
                  "msg": f"Generate bagian {i} dari {total}… (engine ANE)"})
        if mode == "design":
            kw = {"mode": "design",
                  "instruct": control or "Suara pria Indonesia dewasa, hangat dan jelas"}
        elif mode == "ultimate" and (prompt_text or ref == DEFAULT_REF
                                     or "voices/ricky" in ref):
            transcript = prompt_text or DEFAULT_TRANSCRIPT
            kw = {"mode": "clone_continuation",
                  "voice_clone_prompt": voice_prompt(
                      model, ref, "clone_continuation", transcript)}
            if control:
                kw["instruct"] = control
        else:  # clone (ultimate without transcript falls back here)
            kw = {"mode": "clone",
                  "voice_clone_prompt": voice_prompt(model, ref, "clone", None)}
            if control:
                kw["instruct"] = control
        wav = model.generate(chunk, seed=seed_base + i, **kw)[0]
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
    sf.write(out, audio, sr, subtype="PCM_16")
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
    sr = model.sampling_rate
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
        sf.write(os.path.join(out_dir, fname), audio, sr, subtype="PCM_16")
        dur = len(audio) / sr
        scene_infos.append({"file": fname, "duration_s": round(dur, 2)})
        cues.append((offset, offset + dur, text))
        offset += dur + 0.35
        parts.append(audio)
        if idx < len(segments):
            parts.append(gap)

    full = np.concatenate(parts) if len(parts) > 1 else parts[0]
    full_path = os.path.join(out_dir, "full.wav")
    sf.write(full_path, full, sr, subtype="PCM_16")
    with open(os.path.join(out_dir, "naskah.srt"), "w", encoding="utf-8") as f:
        for i, (a, b, text) in enumerate(cues, 1):
            f.write(f"{i}\n{srt_time(a)} --> {srt_time(b)}\n{text}\n\n")
    emit({"type": "done", "id": req.get("id"), "out": full_path,
          "out_dir": out_dir, "scenes": scene_infos,
          "duration_s": round(len(full) / sr, 2)})


def main():
    emit({"type": "status", "msg": "Worker ANE siap. Model dimuat saat generate pertama."})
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
                  "msg": f"Gagal generate (ANE): {e}"})


if __name__ == "__main__":
    main()
