#!/usr/bin/env python3
"""Persistent Gradium Phonon (ptts) TTS worker for the NaraSuara desktop app.

Ultra-fast, ultra-lightweight Rust-backed on-device TTS (~7ms latency,
no PyTorch required). Best for English and supported European/multilingual
voices; supports local voice cloning when the loaded model supports it.
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import worker_common as wc

_model = None
_loaded_key = None


def load_model(lang="en", voice=None):
    global _model, _loaded_key
    lang = lang or os.environ.get("NARASUARA_PHONON_LANG") or "en"
    voice = (voice or "").strip() or None
    key = (lang, voice)
    if _model is not None and _loaded_key == key:
        return _model
    label = f"{lang} · {voice}" if voice else lang
    wc.emit({"type": "status", "msg": f"Memuat Gradium Phonon ({label})…"})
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
    import ptts

    kw = {"lang": lang}
    if voice and voice != "default":
        kw["voice"] = voice
    _model = ptts.TTS(**kw)
    _loaded_key = key
    wc.emit({"type": "status", "msg": f"Phonon siap ({time.time() - t0:.1f} detik)."})
    return _model


def gen_chunk(model, chunk, mode, control, ref, prompt_text, seed,
              cfg_value=1.7, steps=20):
    import numpy as np

    wav = model.synth(chunk)
    return np.asarray(wav, dtype=np.float32).reshape(-1)


def main():
    wc.run_worker_loop(
        ready_msg="Worker Phonon siap. Model dimuat saat generate pertama.",
        err_prefix="Gagal generate (Phonon)",
        on_single=lambda req: wc.handle_single(
            req, lambda: load_model(req.get("lang") or "en", req.get("phonon_voice")),
            lambda m: getattr(m, "sample_rate", 24000), gen_chunk,
            engine_suffix=" (engine Phonon)", subtype="PCM_16"),
        on_segments=lambda req: wc.handle_segments(
            req, lambda: load_model(req.get("lang") or "en", req.get("phonon_voice")),
            lambda m: getattr(m, "sample_rate", 24000), gen_chunk,
            engine_suffix=" (engine Phonon)", subtype="PCM_16"),
    )


if __name__ == "__main__":
    main()
