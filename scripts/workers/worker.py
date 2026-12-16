#!/usr/bin/env python3
# narasuara-worker-version: 0.6.0
"""Persistent VoxCPM2 PyTorch worker for the NaraSuara desktop app.

Protocol: JSON lines on stdin (requests) and stdout (events).
Library chatter is redirected to stderr so stdout stays pure JSON.
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import worker_common as wc

_model = None
_loaded_lora_key = None


def load_model(lora_enabled=True, lora_name=None):
    global _model, _loaded_lora_key
    base_lora = os.environ.get("NARASUARA_LORA_DIR") or os.path.join(wc.BASE, "lora")
    if lora_name and lora_name != "default":
        lora_dir = os.path.join(base_lora, lora_name)
    else:
        lora_dir = base_lora
    has_lora = (
        bool(lora_enabled)
        and os.path.isdir(lora_dir)
        and any(f.endswith((".safetensors", ".ckpt", ".pt")) for f in os.listdir(lora_dir))
    )
    key = lora_dir if has_lora else None
    if _model is not None and _loaded_lora_key == key:
        return _model
    _model = None
    wc.emit({"type": "status", "msg": "Memuat model VoxCPM2… (generate pertama ±1–2 menit)"})
    t0 = time.time()
    # Fix invalid SSL_CERT_FILE when launched from macOS .app bundle
    cert_env = os.environ.get("SSL_CERT_FILE")
    if not cert_env or not os.path.exists(cert_env):
        try:
            import certifi
            os.environ["SSL_CERT_FILE"] = certifi.where()
        except Exception:
            os.environ.pop("SSL_CERT_FILE", None)
    # Use local HuggingFace cache offline when model is already downloaded
    hf_cache = os.path.expanduser("~/.cache/huggingface/hub/models--openbmb--VoxCPM2")
    if os.path.isdir(hf_cache):
        os.environ.setdefault("HF_HUB_OFFLINE", "1")
    import torch  # noqa: F401
    from voxcpm import VoxCPM

    lora_kw = {}
    if has_lora:
        lora_kw["lora_weights_path"] = lora_dir
        cfg_file = os.path.join(lora_dir, "lora_config.json")
        if os.path.exists(cfg_file):
            import json
            from voxcpm.model.voxcpm import LoRAConfig
            with open(cfg_file, encoding="utf-8") as cf:
                raw_cfg = json.load(cf)
            lora_kw["lora_config"] = LoRAConfig(**raw_cfg.get("lora_config", raw_cfg))
        wc.emit({"type": "status", "msg": "Memuat model VoxCPM2 + LoRA suara lokal…"})

    try:
        _model = VoxCPM.from_pretrained(
            "openbmb/VoxCPM2", load_denoiser=False, optimize=False, device="mps", **lora_kw
        )
    except TypeError:
        _model = VoxCPM.from_pretrained(
            "openbmb/VoxCPM2", load_denoiser=False, optimize=False, device="mps"
        )
    _loaded_lora_key = key
    wc.emit({"type": "status", "msg": f"Model siap ({time.time() - t0:.0f} detik)."})
    return _model


def gen_chunk(model, chunk, mode, control, ref, prompt_text, seed,
              cfg_value=2.0, steps=10):
    import torch

    torch.manual_seed(seed)
    kw = {}
    gen_text = chunk
    if mode == "design":
        desc = control or "Suara pria Indonesia dewasa, hangat dan jelas"
        gen_text = f"({desc}){chunk}"
    elif mode == "ultimate" and prompt_text:
        kw = {"reference_wav_path": ref, "prompt_wav_path": ref,
              "prompt_text": prompt_text}
    else:
        kw = {"reference_wav_path": ref}
        if control:
            gen_text = f"({control}){chunk}"
    return model.generate(text=gen_text, cfg_value=cfg_value,
                          inference_timesteps=steps, **kw)


def main():
    wc.run_worker_loop(
        ready_msg="Worker siap. Model dimuat saat generate pertama.",
        err_prefix="Gagal generate",
        on_single=lambda req: wc.handle_single(
            req,
            lambda: load_model(req.get("lora_enabled", True), req.get("lora_name")),
            lambda m: m.tts_model.sample_rate, gen_chunk),
        on_segments=lambda req: wc.handle_segments(
            req,
            lambda: load_model(req.get("lora_enabled", True), req.get("lora_name")),
            lambda m: m.tts_model.sample_rate, gen_chunk),
    )


if __name__ == "__main__":
    main()
