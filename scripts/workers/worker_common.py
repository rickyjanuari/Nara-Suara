# narasuara-worker-version: 0.6.0
"""Shared utilities for NaraSuara persistent TTS workers (ANE & PyTorch).

Handles JSON-lines IPC, text chunking, SRT formatting, NARASUARA_DATA_DIR
resolution, and cooperative cancellation via SIGUSR1 (keeping the loaded
model warm in memory).
"""
import json
import os
import re
import signal
import sys
import traceback

BASE = os.environ.get("NARASUARA_DATA_DIR") or os.path.expanduser("~/voxcpm-ricky")
MAX_CHUNK = 200

_real_stdout = sys.stdout
_cancelled = False


class CancelledError(Exception):
    """Raised when the current generation is cancelled via SIGUSR1."""


def default_ref():
    primary = os.path.join(BASE, "voices", "utama", "ref.wav")
    if os.path.exists(primary):
        return primary
    legacy = os.path.join(BASE, "ref_ricky.wav")
    if os.path.exists(legacy):
        return legacy
    return primary


def setup_worker_stdio():
    """Redirect library stdout chatter to stderr; keep real stdout for JSON."""
    global _real_stdout
    _real_stdout = os.fdopen(os.dup(1), "w", buffering=1)
    os.dup2(2, 1)


def install_cancel_handler():
    """Install SIGUSR1 handler for cooperative cancellation between chunks."""
    def _on_cancel(_signum, _frame):
        global _cancelled
        _cancelled = True

    if hasattr(signal, "SIGUSR1"):
        signal.signal(signal.SIGUSR1, _on_cancel)


def reset_cancel():
    global _cancelled
    _cancelled = False


def check_cancelled():
    if _cancelled:
        raise CancelledError("Dibatalkan oleh pengguna.")


def emit(obj):
    _real_stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    _real_stdout.flush()


def split_chunks(text, max_chunk=MAX_CHUNK):
    text = re.sub(r"\s+", " ", text).strip()
    if not text:
        return []
    if len(text) <= max_chunk:
        return [text]
    sentences = re.split(r"(?<=[.!?…])\s+", text)
    chunks, cur = [], ""
    for s in sentences:
        while len(s) > max_chunk:
            cut = s.rfind(",", 0, max_chunk)
            if cut < max_chunk // 2:
                cut = s.rfind(" ", 0, max_chunk)
            if cut <= 0:
                cut = max_chunk
            piece, s = s[:cut].strip(), s[cut:].strip()
            if cur:
                chunks.append(cur)
                cur = ""
            chunks.append(piece)
        if cur and len(cur) + 1 + len(s) > max_chunk:
            chunks.append(cur)
            cur = s
        else:
            cur = f"{cur} {s}".strip()
    if cur:
        chunks.append(cur)
    return [c for c in chunks if c]


def srt_time(sec):
    ms = int(round(max(0.0, sec) * 1000))
    h, ms = divmod(ms, 3600000)
    m, ms = divmod(ms, 60000)
    s, ms = divmod(ms, 1000)
    return f"{h:02d}:{m:02d}:{s:02d},{ms:03d}"


def make_shorts_cues(cues, max_words=4):
    """Split scene cues into short 3-5 word captions for vertical videos (Shorts/Reels)."""
    out = []
    for start, end, text in cues:
        words = text.split()
        if not words:
            continue
        groups = [
            " ".join(words[i:i + max_words])
            for i in range(0, len(words), max_words)
        ]
        total_chars = sum(len(g) for g in groups) or 1
        dur = max(0.0, end - start)
        cur = start
        for idx, g in enumerate(groups):
            nxt = end if idx == len(groups) - 1 else cur + dur * (len(g) / total_chars)
            out.append((cur, nxt, g))
            cur = nxt
    return out


def apply_edge_fade(wav, sr, fade_ms=10):
    """Apply a short linear fade-in/out to prevent clicks at chunk boundaries."""
    import numpy as np

    arr = np.asarray(wav, dtype=np.float32).copy()
    n = min(int(sr * fade_ms / 1000.0), len(arr) // 2)
    if n > 1:
        ramp = np.linspace(0.0, 1.0, n, dtype=np.float32)
        arr[:n] *= ramp
        arr[-n:] *= ramp[::-1]
    return arr


# ---------- Acting tags ----------
_STYLE_TAGS = {
    "bisik": "berbisik pelan, intim, dekat mikrofon",
    "whisper": "berbisik pelan, intim, dekat mikrofon",
    "tekanan": "penuh tekanan dan penekanan, tegas, berenergi",
    "emphasis": "penuh tekanan dan penekanan, tegas, berenergi",
    "cepat": "bicara lebih cepat dan bersemangat",
    "fast": "bicara lebih cepat dan bersemangat",
    "lambat": "bicara lebih lambat, tenang, jeda jelas",
    "slow": "bicara lebih lambat, tenang, jeda jelas",
    "ceria": "nada ceria dan hangat",
    "cheerful": "nada ceria dan hangat",
    "serius": "nada serius dan mantap",
    "serious": "nada serius dan mantap",
    "normal": "", "reset": "",
}
_TAG_RE = re.compile(r"\[([^\]]+)\]")

def parse_acting_tags(text):
    """Return list of ("pause", secs) / ("speech", text, style|None)."""
    parts, style, pos = [], None, 0
    def push(t):
        t = re.sub(r"\s+", " ", t).strip()
        if not t:
            return
        if parts and parts[-1][0] == "speech" and parts[-1][2] == style:
            parts[-1] = ("speech", parts[-1][1] + " " + t, style)
        else:
            parts.append(("speech", t, style))
    for m in _TAG_RE.finditer(text):
        inner = m.group(1).strip().lower()
        words = inner.split()
        head = words[0] if words else ""
        if head in ("jeda", "pause"):
            push(text[pos:m.start()])
            try:
                secs = float(words[1].replace(",", ".")) if len(words) > 1 else 0.5
            except ValueError:
                secs = 0.5
            parts.append(("pause", max(0.05, min(10.0, secs))))
            pos = m.end()
        elif head in _STYLE_TAGS:
            push(text[pos:m.start()])
            style = _STYLE_TAGS[head] or None
            pos = m.end()
    push(text[pos:])
    return parts

def strip_acting_tags(text):
    return " ".join(p[1] for p in parse_acting_tags(text) if p[0] == "speech")

def has_acting_tags(text):
    parts = parse_acting_tags(text)
    return len(parts) > 1 or (parts and (parts[0][0] == "pause"
                                         or parts[0][2] is not None))


def gen_audio(model, sr, text, mode, control, ref, prompt_text, gen_chunk,
              engine_suffix="", seed_base=42, scene=None, total_scenes=None,
              cfg_value=2.0, steps=10, pause_s=0.25):
    import numpy as np

    if has_acting_tags(text):
        parts = []
        for part in parse_acting_tags(text):
            if part[0] == "pause":
                parts.append(np.zeros(int(sr * part[1]), dtype=np.float32))
            else:
                ctl = ", ".join(x for x in [control, part[2] or ""] if x)
                audio, _ = gen_audio(
                    model, sr, part[1], mode, ctl, ref, prompt_text,
                    gen_chunk, engine_suffix=engine_suffix,
                    seed_base=seed_base, scene=scene,
                    total_scenes=total_scenes, cfg_value=cfg_value,
                    steps=steps, pause_s=pause_s)
                parts.append(audio)
        return np.concatenate(parts), sr
    chunks = split_chunks(text)
    total = len(chunks)
    parts = []
    silence = np.zeros(int(sr * max(0.0, float(pause_s))), dtype=np.float32)
    ref = ref or default_ref()
    for i, chunk in enumerate(chunks, 1):
        check_cancelled()
        ev = {"type": "progress", "chunk": i, "total": total}
        if scene is not None:
            ev.update({"scene": scene, "total_scenes": total_scenes})
            emit(ev)
            emit({"type": "status",
                  "msg": f"Generate scene {scene} dari {total_scenes}"
                         + (f", bagian {i} dari {total}…" if total > 1 else "…")
                         + engine_suffix})
        else:
            emit(ev)
            emit({"type": "status",
                  "msg": f"Generate bagian {i} dari {total}…{engine_suffix}"})
        wav = gen_chunk(model, chunk, mode, control, ref, prompt_text,
                        seed_base + i, cfg_value=cfg_value, steps=steps)
        parts.append(apply_edge_fade(wav, sr))
        if i < total and len(silence) > 0:
            parts.append(silence)
    audio = np.concatenate(parts) if len(parts) > 1 else parts[0]
    return audio, sr


def handle_single(req, load_model, get_sr, gen_chunk, engine_suffix="", subtype=None):
    import soundfile as sf

    text = (req.get("text") or "").strip()
    out = req.get("out")
    if not text:
        raise ValueError("Teks kosong.")
    if not out:
        raise ValueError("Path output tidak diberikan.")
    model = load_model()
    sr = get_sr(model)
    audio, sr = gen_audio(
        model, sr, text, req.get("mode") or "clone",
        (req.get("control") or "").strip(),
        req.get("ref"), req.get("prompt_text"),
        gen_chunk=gen_chunk, engine_suffix=engine_suffix,
        cfg_value=float(req.get("cfg_value") or 2.0),
        steps=int(req.get("steps") or 10),
        pause_s=float(req.get("pause_s") if req.get("pause_s") is not None else 0.25),
    )
    os.makedirs(os.path.dirname(out), exist_ok=True)
    sf.write(out, audio, sr, **({"subtype": subtype} if subtype else {}))
    emit({"type": "done", "id": req.get("id"), "out": out,
          "duration_s": round(len(audio) / sr, 2)})


def handle_segments(req, load_model, get_sr, gen_chunk, engine_suffix="", subtype=None):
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
    sr = get_sr(model)
    gap = np.zeros(int(sr * 0.35), dtype=np.float32)

    scene_infos, parts, cues = [], [], []
    offset = 0.0
    write_kw = {"subtype": subtype} if subtype else {}
    for idx, seg in enumerate(segments, 1):
        check_cancelled()
        text = (seg.get("text") or "").strip()
        if not text:
            raise ValueError(f"Scene {idx} kosong.")
        audio, _ = gen_audio(
            model, sr, text, mode,
            (seg.get("control") or "").strip(),
            seg.get("ref"), seg.get("prompt_text"),
            gen_chunk=gen_chunk, engine_suffix=engine_suffix,
            seed_base=42 + idx * 100,
            scene=idx, total_scenes=len(segments),
            cfg_value=float(req.get("cfg_value") or 2.0),
            steps=int(req.get("steps") or 10),
            pause_s=float(req.get("pause_s") if req.get("pause_s") is not None else 0.25),
        )
        fname = f"scene-{idx:02d}.wav"
        sf.write(os.path.join(out_dir, fname), audio, sr, **write_kw)
        dur = len(audio) / sr
        scene_infos.append({"file": fname, "duration_s": round(dur, 2)})
        cues.append((offset, offset + dur, strip_acting_tags(text)))
        offset += dur + 0.35
        parts.append(audio)
        if idx < len(segments):
            parts.append(gap)

    full = np.concatenate(parts) if len(parts) > 1 else parts[0]
    full_path = os.path.join(out_dir, "full.wav")
    sf.write(full_path, full, sr, **write_kw)
    with open(os.path.join(out_dir, "naskah.srt"), "w", encoding="utf-8") as f:
        for i, (a, b, text) in enumerate(cues, 1):
            f.write(f"{i}\n{srt_time(a)} --> {srt_time(b)}\n{text}\n\n")
    with open(os.path.join(out_dir, "naskah-shorts.srt"), "w", encoding="utf-8") as f:
        for i, (a, b, text) in enumerate(make_shorts_cues(cues), 1):
            f.write(f"{i}\n{srt_time(a)} --> {srt_time(b)}\n{text}\n\n")
    emit({"type": "done", "id": req.get("id"), "out": full_path,
          "out_dir": out_dir, "scenes": scene_infos,
          "duration_s": round(len(full) / sr, 2)})


def run_worker_loop(ready_msg, err_prefix, on_single, on_segments):
    setup_worker_stdio()
    install_cancel_handler()
    emit({"type": "status", "msg": ready_msg})
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except Exception:
            emit({"type": "error", "msg": "Permintaan tidak valid (bukan JSON)."})
            continue
        reset_cancel()
        try:
            if req.get("type") == "segments":
                on_segments(req)
            else:
                on_single(req)
        except CancelledError as e:
            emit({"type": "error", "id": req.get("id"),
                  "cancelled": True, "msg": str(e)})
        except Exception as e:
            traceback.print_exc(file=sys.stderr)
            emit({"type": "error", "id": req.get("id"),
                  "msg": f"{err_prefix}: {e}"})
