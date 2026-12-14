#!/bin/bash

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
OUTPUT_DIR="$PROJECT_ROOT/src-tauri/binaries"

echo "Building transcription server sidecar..."

PYTHON=python3.14

if [ ! -x "$SCRIPT_DIR/venv/bin/$PYTHON" ]; then
    echo "Creating virtual environment with $PYTHON..."
    rm -rf "$SCRIPT_DIR/venv"
    "$PYTHON" -m venv "$SCRIPT_DIR/venv"
fi

source "$SCRIPT_DIR/venv/bin/activate"

if [ "${1:-}" = "--fingerprint" ]; then
    cd "$SCRIPT_DIR"
    mkdir -p build
    {
        sw_vers -productVersion | cut -d. -f1
        python -VV
        pip install --dry-run --ignore-installed -r requirements.txt | grep "^Would install"
        shasum -a 256 *.py build.sh requirements.txt
    } > build/fingerprint.txt
    cat build/fingerprint.txt
    exit 0
fi

echo "Installing dependencies..."
pip install --upgrade pip
pip install -r "$SCRIPT_DIR/requirements.txt"

echo "Building executable with PyInstaller..."
cd "$SCRIPT_DIR"
pyinstaller \
    --onefile \
    --name transcribe-server \
    --distpath "$OUTPUT_DIR" \
    --clean \
    --noconfirm \
    --hidden-import=mlx._reprlib_fix \
    --hidden-import=mlx.core \
    --hidden-import=soundfile \
    --hidden-import=parakeet_mlx.audio \
    --collect-all=mlx \
    --collect-all=parakeet_mlx \
    transcribe_server.py

TARGET_TRIPLE=$(rustc -vV | grep host | awk '{print $2}')
BINARY_PATH="$OUTPUT_DIR/transcribe-server"
FINAL_PATH="$OUTPUT_DIR/transcribe-server-$TARGET_TRIPLE"

if [ -f "$BINARY_PATH" ]; then
    mv "$BINARY_PATH" "$FINAL_PATH"
    chmod +x "$FINAL_PATH"
    echo "Built: $FINAL_PATH"
else
    echo "Error: Binary not found at $BINARY_PATH"
    exit 1
fi

echo "Sidecar build complete!"
