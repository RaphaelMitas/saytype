#!/usr/bin/env python3
"""
End-to-end test for the frozen transcription sidecar binary.

Trains a custom word with --train, as vocab.rs runs it, then serves over
stdin/stdout IPC with --vocab-dir, as sidecar.rs does, and transcribes with the
trained head.

The point of running the *frozen* binary rather than transcribe_server.py is
that PyInstaller bundling breaks silently (missing hidden imports, missing MLX
data files) in ways the source tree never reveals.

Usage:
    ./sidecar_e2e.py <path-to-sidecar-binary> [--fixture FILE] [--expect TEXT]
"""

import argparse
import json
import queue
import re
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

if sys.version_info < (3, 10):
    sys.exit(f"sidecar_e2e.py needs Python >= 3.10, found {sys.version.split()[0]}")

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FIXTURE = REPO_ROOT / "tests" / "fixtures" / "hello.wav"
DEFAULT_EXPECT = "The quick brown fox jumps over the lazy dog."

READY_TIMEOUT = 900.0
TRANSCRIBE_TIMEOUT = 180.0
TRAIN_TIMEOUT = 900.0


class TestFailure(Exception):
    """A test assertion failed."""


def normalize(text: str) -> str:
    """Casing and punctuation are not part of the contract; words are.

    Keep in sync with `normalize` in src-tauri/src/e2e.rs: punctuation maps to
    a space and runs collapse, so "twenty-one" == "twenty one" in both suites.
    """
    return " ".join(re.sub(r"[^a-z0-9]", " ", text.lower()).split())


def assert_transcript(actual: str, expected: str, mode: str) -> None:
    if normalize(actual) != normalize(expected):
        raise TestFailure(f"{mode}: expected transcript {expected!r}, got {actual!r}")
    print(f"  transcript OK: {actual!r}")


class LineReader:
    """Reads lines off a pipe in a background thread so we can apply timeouts."""

    def __init__(self, stream, label: str):
        self._queue: queue.Queue[str | None] = queue.Queue()
        self._label = label
        self._thread = threading.Thread(target=self._pump, args=(stream,), daemon=True)
        self._thread.start()

    def _pump(self, stream) -> None:
        for line in stream:
            self._queue.put(line.rstrip("\n"))
        self._queue.put(None)

    def next_line(self, timeout: float) -> str:
        try:
            line = self._queue.get(timeout=timeout)
        except queue.Empty:
            raise TestFailure(
                f"timed out after {timeout:.0f}s waiting for a line on {self._label}"
            ) from None
        if line is None:
            raise TestFailure(f"{self._label} closed before the expected line arrived")
        print(f"  <{self._label}> {line}")
        return line

    def wait_for(self, needle: str, timeout: float) -> str:
        """Consume lines until one contains `needle`."""
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TestFailure(f"timed out waiting for {needle!r} on {self._label}")
            line = self.next_line(remaining)
            if needle in line:
                return line


def next_json(reader: LineReader, timeout: float) -> dict:
    line = reader.next_line(timeout)
    try:
        return json.loads(line)
    except json.JSONDecodeError as e:
        raise TestFailure(f"expected JSON on stdout, got {line!r} ({e})") from None


def terminate(proc: subprocess.Popen) -> None:
    if proc.poll() is not None:
        return
    proc.terminate()
    try:
        proc.wait(timeout=15)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=15)


def test_train_mode(binary: Path, fixture: Path, expected: str) -> None:
    """--train writes a head, and a serving sidecar swaps it in before transcribing."""
    print("\n=== --train, then IPC with --vocab-dir ===")
    with tempfile.TemporaryDirectory() as tmp:
        vocab = Path(tmp)
        job = vocab / "job.json"
        example_text = "I use Saytype every day."
        example = vocab / "example.wav"
        subprocess.run(
            ["say", "-o", str(example), "--data-format=LEI16@16000", "--", example_text],
            check=True,
        )
        spec = {"words": [{"word": "Saytype", "say_as": None}]}
        job.write_text(
            json.dumps(
                {
                    "words": spec["words"],
                    "examples": [{"id": "example", "audio": str(example), "text": example_text}],
                    "cache_dir": str(vocab / "cache"),
                    "head_path": str(vocab / "head.safetensors"),
                    "meta_path": str(vocab / "head.json"),
                    "spec": spec,
                }
            )
        )
        proc = subprocess.run(
            [str(binary), "--train", str(job)],
            capture_output=True,
            text=True,
            timeout=TRAIN_TIMEOUT,
            check=False,
        )
        lines = [json.loads(line) for line in proc.stdout.splitlines() if line.startswith("{")]
        if proc.returncode != 0 or not lines or lines[-1].get("success") is not True:
            raise TestFailure(f"--train failed: {lines[-1:] or proc.stdout!r}\n{proc.stderr}")
        if not any("progress" in line for line in lines):
            raise TestFailure("--train reported no progress")
        meta = json.loads((vocab / "head.json").read_text())
        if meta.get("spec") != spec or not (vocab / "head.safetensors").exists():
            raise TestFailure(f"--train wrote an unexpected head: {meta}")
        print(f"  trained, {len(lines)} progress lines")

        serve = subprocess.Popen(
            [str(binary), "--vocab-dir", str(vocab)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        try:
            stdout = LineReader(serve.stdout, "stdout")
            stderr = LineReader(serve.stderr, "stderr")
            assert serve.stdin is not None
            stdout.wait_for('"ready"', READY_TIMEOUT)
            serve.stdin.write(
                json.dumps({"command": "transcribe", "audio_path": str(fixture)}) + "\n"
            )
            serve.stdin.flush()
            stderr.wait_for("[VOCAB] Applied head", TRANSCRIBE_TIMEOUT)
            result = next_json(stdout, TRANSCRIBE_TIMEOUT)
            if not result.get("success"):
                raise TestFailure(f"transcribe with trained head failed: {result.get('error')}")
            assert_transcript(result.get("text", ""), expected, "IPC with trained head")
        finally:
            terminate(serve)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="Path to the frozen sidecar binary")
    parser.add_argument("--fixture", type=Path, default=DEFAULT_FIXTURE)
    parser.add_argument("--expect", type=str, default=DEFAULT_EXPECT)
    args = parser.parse_args()

    if not args.binary.exists():
        print(f"Sidecar binary not found: {args.binary}", file=sys.stderr)
        return 1
    if not args.fixture.exists():
        print(f"Fixture not found: {args.fixture}", file=sys.stderr)
        return 1

    print(f"Sidecar: {args.binary}")
    print(f"Fixture: {args.fixture}")
    print(f"Expect:  {args.expect!r}")

    started = time.monotonic()
    try:
        test_train_mode(args.binary, args.fixture, args.expect)
    except (TestFailure, subprocess.TimeoutExpired, OSError) as e:
        print(f"  FAIL: {e}")
        return 1
    print(f"  PASS ({time.monotonic() - started:.1f}s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
