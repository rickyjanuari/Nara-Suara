#!/usr/bin/env python3
"""Persistent VoxCPM2 ANE worker for the NaraSuara desktop app.

Same JSON-lines protocol as worker.py (PyTorch), but inference runs on the
Apple Neural Engine via tinkerbox-ane (Core AI). Model loads once and stays
resident; voice clone prompts are cached per reference/mode.
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import worker_common as wc

_model = None
_voice_cache = {}


def load_model():
    global _model
    if _model is not None:
        return _model
    wc.emit({"type": "status", "msg": "Memuat model ANE… (generate pertama saja)"})
    t0 = time.time()
    import tinkerbox_ane

    _model = tinkerbox_ane.load("voxcpm2")
    wc.emit({"type": "status", "msg": f"Model ANE siap ({time.time() - t0:.0f} detik)."})
    return _model


def voice_prompt(model, ref, mode, prompt_text):
    key = (ref, mode, prompt_text or "")
    if key not in _voice_cache:
        _voice_cache[key] = model.create_voice_clone_prompt(
            ref, prompt_text or None, mode=mode)
    return _voice_cache[key]


def gen_chunk(model, chunk, mode, control, ref, prompt_text, seed,
              cfg_value=2.0, steps=10):
    if mode == "design":
        kw = {"mode": "design",
              "instruct": control or "Suara pria Indonesia dewasa, hangat dan jelas"}
    elif mode == "ultimate" and prompt_text:
        kw = {"mode": "clone_continuation",
              "voice_clone_prompt": voice_prompt(
                  model, ref, "clone_continuation", prompt_text)}
        if control:
            kw["instruct"] = control
    else:
        kw = {"mode": "clone",
              "voice_clone_prompt": voice_prompt(model, ref, "clone", None)}
        if control:
            kw["instruct"] = control
    return model.generate(chunk, seed=seed, **kw)[0]


def main():
    wc.run_worker_loop(
        ready_msg="Worker ANE siap. Model dimuat saat generate pertama.",
        err_prefix="Gagal generate (ANE)",
        on_single=lambda req: wc.handle_single(
            req, load_model, lambda m: m.sampling_rate, gen_chunk,
            engine_suffix=" (engine ANE)", subtype="PCM_16"),
        on_segments=lambda req: wc.handle_segments(
            req, load_model, lambda m: m.sampling_rate, gen_chunk,
            engine_suffix=" (engine ANE)", subtype="PCM_16"),
    )


if __name__ == "__main__":
    main()
