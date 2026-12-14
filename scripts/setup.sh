#!/usr/bin/env bash
# NaraSuara engine setup — idempotent, safe to re-run.
# Usage: scripts/setup.sh [--engine ane|fast|pytorch|all] [--dry-run]
set -euo pipefail

ENGINE="ane"
DRY_RUN=0
while [ $# -gt 0 ]; do
  case "$1" in
    --engine) ENGINE="${2:?--engine needs a value}"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) echo "Usage: $0 [--engine ane|fast|pytorch|all] [--dry-run]"; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
done

DATA_DIR="${NARASUARA_DATA_DIR:-$HOME/voxcpm-ricky}"
REPO_DIR="$(cd "$(dirname "$0")/.." && pwd)"
PYTHON_BIN="$(command -v python3.12 || command -v python3 || true)"

run() {
  if [ "$DRY_RUN" = 1 ]; then echo "[dry-run] $*"; else echo "+ $*"; "$@"; fi
}

echo "NaraSuara setup — engine: $ENGINE, data dir: $DATA_DIR"
[ "$(uname -s)" = "Darwin" ] || { echo "NaraSuara membutuhkan macOS (Apple Silicon)."; exit 1; }
[ "$(uname -m)" = "arm64" ] || { echo "NaraSuara membutuhkan Apple Silicon (arm64)."; exit 1; }
[ -n "$PYTHON_BIN" ] || { echo "Python 3.12 tidak ditemukan. Install: brew install python@3.12"; exit 1; }

run mkdir -p "$DATA_DIR/voices" "$DATA_DIR/outputs" "$DATA_DIR/bin" "$DATA_DIR/watch/done"
# CLI narasuara (bicara ke API lokal app). Tambahkan $DATA_DIR/bin ke PATH.
run cp "$REPO_DIR/scripts/narasuara_cli.py" "$DATA_DIR/bin/narasuara"
run chmod +x "$DATA_DIR/bin/narasuara"
# Worker membawa stempel versi (komentar narasuara-worker-version di baris
# atas). Bila worker terpasang berbeda dari versi repo (lebih lama atau
# hasil edit manual), backup dulu ke .bak-<timestamp> lalu timpa dengan
# versi repo agar perbaikan worker sampai ke instalasi lama. Idempotent:
# file yang sudah identik tidak disentuh.
for w in worker_common.py worker.py ane_worker.py; do
  src="$REPO_DIR/scripts/workers/$w"
  dst="$DATA_DIR/$w"
  if [ ! -f "$dst" ]; then
    run cp "$src" "$dst"
  elif cmp -s "$src" "$dst"; then
    echo "Worker $w sudah versi terbaru — dilewati."
  else
    bak="$dst.bak-$(date +%Y%m%d%H%M%S)"
    echo "Worker $w berbeda dari repo — backup ke $bak lalu upgrade."
    run cp "$dst" "$bak"
    run cp "$src" "$dst"
  fi
done

setup_ane() {
  echo "== Engine Tercepat (ANE) — butuh macOS 27 =="
  if [ ! -x "$DATA_DIR/ane-env/bin/python" ]; then
    run "$PYTHON_BIN" -m venv "$DATA_DIR/ane-env"
  fi
  run "$DATA_DIR/ane-env/bin/pip" install --upgrade pip
  run "$DATA_DIR/ane-env/bin/pip" install "tinkerbox-ane[speech]" mlx-whisper
  echo "Model ANE (~4 GB, subset chip kamu) terunduh otomatis saat generate pertama."
}

setup_fast() {
  echo "== Engine Cepat (Rust/Metal, voxcpm-rs) =="
  if [ -x "$DATA_DIR/bin/voxcpm" ]; then
    echo "bin/voxcpm sudah ada — dilewati."
    return
  fi
  command -v cargo >/dev/null || { echo "Cargo tidak ditemukan. Install Rust: https://rustup.rs"; exit 1; }
  SRC="$DATA_DIR/voxcpm-rs-src"
  if [ ! -d "$SRC" ]; then
    run git clone https://github.com/tyrchen/voxcpm-rs "$SRC"
  fi
  echo "Catatan: build butuh Metal Toolchain Xcode (xcodebuild -downloadComponent MetalToolchain)."
  run cargo build --release --manifest-path "$SRC/Cargo.toml"
  run cp "$SRC/target/release/voxcpm" "$DATA_DIR/bin/voxcpm"
  echo "Model 8-bit (~3,2 GB) terunduh otomatis saat generate pertama."
}

setup_pytorch() {
  echo "== Engine Kualitas Maksimum (PyTorch, opsional, paling lambat) =="
  if [ ! -x "$DATA_DIR/.venv/bin/python" ]; then
    run "$PYTHON_BIN" -m venv "$DATA_DIR/.venv"
  fi
  run "$DATA_DIR/.venv/bin/pip" install --upgrade pip
  run "$DATA_DIR/.venv/bin/pip" install voxcpm
}

case "$ENGINE" in
  ane) setup_ane ;;
  fast) setup_fast ;;
  pytorch) setup_pytorch ;;
  all) setup_ane; setup_fast; setup_pytorch ;;
  *) echo "Engine tidak dikenal: $ENGINE (ane|fast|pytorch|all)" >&2; exit 1 ;;
esac

echo "Selesai. Buka NaraSuara.app, tambahkan suara pertamamu di tab Kelola Suara, lalu generate."
