#!/usr/bin/env python3
"""CLI NaraSuara — bicara ke API lokal app (127.0.0.1, token dari settings).

Syarat: app NaraSuara berjalan dan API lokal diaktifkan di Pengaturan.
Token dibaca otomatis dari <data>/settings.json (atau env NARASUARA_TOKEN).

Contoh:
  narasuara health
  narasuara voices
  narasuara generate --text "Halo dunia" --voice ricky --engine ane
  narasuara generate --file naskah.txt
  narasuara naskah --file naskah.txt   (scene dipisah baris kosong)
"""
import argparse
import json
import os
import sys
import urllib.error
import urllib.request

BASE = os.environ.get("NARASUARA_DATA_DIR") or os.path.expanduser("~/voxcpm-ricky")


def api_config():
    port, token = 8790, os.environ.get("NARASUARA_TOKEN", "")
    try:
        with open(os.path.join(BASE, "settings.json"), encoding="utf-8") as f:
            s = json.load(f)
        port = int(s.get("api_port") or port)
        token = token or s.get("api_token") or ""
    except Exception:
        pass
    return port, token


def call(method, path, body=None):
    port, token = api_config()
    url = f"http://127.0.0.1:{port}{path}"
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(url, data=data, method=method)
    req.add_header("Content-Type", "application/json")
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(req, timeout=3600) as resp:
            return json.loads(resp.read().decode())
    except urllib.error.HTTPError as e:
        detail = e.read().decode(errors="replace")
        sys.exit(f"Error {e.code}: {detail}")
    except urllib.error.URLError:
        sys.exit(
            "Tidak bisa menghubungi NaraSuara. Pastikan app berjalan dan "
            "API lokal diaktifkan (Pengaturan > API lokal > Aktifkan API)."
        )


def read_text(args):
    if args.file:
        with open(args.file, encoding="utf-8") as f:
            return f.read().strip()
    return (args.text or "").strip()


def main():
    ap = argparse.ArgumentParser(prog="narasuara", description="CLI NaraSuara (API lokal)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("health")
    sub.add_parser("voices")
    for name in ("karaoke", "timeline"):
        p = sub.add_parser(name)
        p.add_argument("path", help="File wav (karaoke) / folder naskah (timeline)")
    for name in ("generate", "naskah"):
        p = sub.add_parser(name)
        p.add_argument("--text", default="")
        p.add_argument("--file", default="")
        p.add_argument("--voice", default="")
        p.add_argument("--engine", default="ane",
                       choices=["ane", "fast", "pytorch"])
        p.add_argument("--mode", default="clone",
                       choices=["clone", "ultimate", "design"])
        p.add_argument("--control", default="")
        p.add_argument("--out", default="",
                       help="Salin hasil ke path ini (generate saja)")
    args = ap.parse_args()

    if args.cmd == "health":
        print(json.dumps(call("GET", "/health"), ensure_ascii=False))
    elif args.cmd == "voices":
        for v in call("GET", "/voices").get("voices", []):
            mark = " (utama)" if v.get("is_default") else ""
            print(f"{v['slug']}\t{v['name']}{mark}")
    elif args.cmd == "karaoke":
        print(json.dumps(call("POST", "/karaoke",
              {"path": os.path.abspath(args.path)}), ensure_ascii=False))
    elif args.cmd == "timeline":
        print(json.dumps(call("POST", "/timeline",
              {"dir": os.path.abspath(args.path)}), ensure_ascii=False))
    elif args.cmd == "generate":
        text = read_text(args)
        if not text:
            sys.exit("Isi --text atau --file.")
        res = call("POST", "/generate", {
            "text": text, "voice": args.voice, "engine": args.engine,
            "mode": args.mode, "control": args.control,
        })
        out = res.get("out", "")
        if args.out and out:
            import shutil
            shutil.copyfile(out, args.out)
            out = args.out
        print(out)
    elif args.cmd == "naskah":
        text = read_text(args)
        scenes = [s.strip() for s in text.split("\n\n") if s.strip()]
        if not scenes:
            sys.exit("Naskah kosong.")
        res = call("POST", "/naskah", {
            "scenes": [{"text": s, "voice": args.voice,
                        "control": args.control} for s in scenes],
            "engine": args.engine, "mode": args.mode,
        })
        print(res.get("out_dir") or res.get("out", ""))


if __name__ == "__main__":
    main()
