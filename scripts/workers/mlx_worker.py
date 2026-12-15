#!/usr/bin/env python3
"""Persistent MLX-Audio TTS worker for the NaraSuara desktop app.

Runs natively on Apple Silicon GPU via MLX (mlx-audio). Default model is
Qwen3-TTS-12Hz-0.6B-Base-bf16 (fast zero-shot voice cloning, multilingual);
override via NARASUARA_MLX_MODEL env var.
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import worker_common as wc

DEFAULT_MLX_MODEL = "mlx-community/Qwen3-TTS-12Hz-0.6B-Base-bf16"
_model = None
_loaded_id = None


def load_model(model_id=None):
    global _model, _loaded_id
    model_id = model_id or os.environ.get("NARASUARA_MLX_MODEL") or DEFAULT_MLX_MODEL
    if _model is not None and _loaded_id == model_id:
        return _model
    wc.emit({"type": "status", "msg": f"Memuat model MLX ({model_id.split('/')[-1]})…"})
    t0 = time.time()
    for k in ("HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "ALL_PROXY", "all_proxy"):
        v = os.environ.get(k, "")
        if "127.0.0.1" in v or "localhost" in v:
            os.environ.pop(k, None)
    cert_env = os.environ.get("SSL_CERT_FILE")
    if not cert_env or not os.path.exists(cert_env):
        try:
            import certifi
            os.environ["SSL_CERT_FILE"] = certifi.where()
        except Exception:
            os.environ.pop("SSL_CERT_FILE", None)
    import mlx_audio.tts as mlx_tts

    _model = mlx_tts.load(model_id)
    _loaded_id = model_id
    wc.emit({"type": "status", "msg": f"Model MLX siap ({time.time() - t0:.0f} detik)."})
    return _model


def gen_chunk(model, chunk, mode, control, ref, prompt_text, seed,
              cfg_value=1.7, steps=20):
    import numpy as np

    kw = {"verbose": False}
    if mode != "design" and ref:
        kw["ref_audio"] = ref
    if mode == "ultimate" and prompt_text:
        kw["ref_text"] = prompt_text
    if mode != "ultimate" and control:
        kw["instruct"] = control

    parts = []
    for res in model.generate(text=chunk, **kw):
        if res.audio is not None:
            parts.append(np.asarray(res.audio, dtype=np.float32).reshape(-1))
    if not parts:
        raise RuntimeError("Model MLX tidak menghasilkan audio.")
    return np.concatenate(parts) if len(parts) > 1 else parts[0]


def main():
    wc.run_worker_loop(
        ready_msg="Worker MLX siap. Model dimuat saat generate pertama.",
        err_prefix="Gagal generate (MLX)",
        on_single=lambda req: wc.handle_single(
            req, lambda: load_model(req.get("mlx_model")), lambda m: getattr(m, "sample_rate", 24000), gen_chunk,
            engine_suffix=" (engine MLX)", subtype="PCM_16"),
        on_segments=lambda req: wc.handle_segments(
            req, lambda: load_model(req.get("mlx_model")), lambda m: getattr(m, "sample_rate", 24000), gen_chunk,
            engine_suffix=" (engine MLX)", subtype="PCM_16"),
    )


if __name__ == "__main__":
    main()
