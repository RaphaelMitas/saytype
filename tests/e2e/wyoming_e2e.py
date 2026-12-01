#!/usr/bin/env python3
"""
Runs the built Saytype.app in Server mode and talks to it with the `wyoming`
library Home Assistant uses. Needs `pip install wyoming`.
"""

import argparse
import asyncio
import os
import subprocess
import sys
import time
import wave
from pathlib import Path

from sidecar_e2e import (
    DEFAULT_EXPECT,
    DEFAULT_FIXTURE,
    READY_TIMEOUT,
    REPO_ROOT,
    TRANSCRIBE_TIMEOUT,
    TestFailure,
    assert_transcript,
    terminate,
)
from wyoming.asr import Transcribe, Transcript
from wyoming.audio import AudioChunk, AudioStart, AudioStop
from wyoming.client import AsyncTcpClient
from wyoming.error import Error
from wyoming.info import Describe, Info

DEFAULT_APP = REPO_ROOT / "src-tauri/target/release/bundle/macos/Saytype.app/Contents/MacOS/Saytype"
PORT = 8765
FRAMES_PER_CHUNK = 1024


async def describe(host: str) -> Info | None:
    try:
        async with AsyncTcpClient(host, PORT) as client:
            await client.write_event(Describe().event())
            event = await asyncio.wait_for(client.read_event(), timeout=5)
    except (OSError, asyncio.TimeoutError):
        return None
    if event is None or not Info.is_type(event.type):
        return None
    return Info.from_event(event)


async def wait_until_serving(app: subprocess.Popen) -> Info:
    deadline = time.monotonic() + READY_TIMEOUT
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise TestFailure(f"the app exited with {app.returncode} before it served")
        info = await describe("127.0.0.1")
        if info is not None:
            return info
        await asyncio.sleep(2)
    raise TestFailure(f"timed out after {READY_TIMEOUT:.0f}s waiting for the app to serve")


async def transcribe(host: str, fixture: Path) -> str:
    with wave.open(str(fixture), "rb") as wav:
        audio_format = (wav.getframerate(), wav.getsampwidth(), wav.getnchannels())
        async with AsyncTcpClient(host, PORT) as client:
            await client.write_event(Transcribe(language="en").event())
            await client.write_event(AudioStart(*audio_format).event())
            while frames := wav.readframes(FRAMES_PER_CHUNK):
                await client.write_event(AudioChunk(*audio_format, audio=frames).event())
            await client.write_event(AudioStop().event())
            while True:
                event = await asyncio.wait_for(client.read_event(), timeout=TRANSCRIBE_TIMEOUT)
                if event is None:
                    raise TestFailure(f"{host} closed the connection without a transcript")
                if Error.is_type(event.type):
                    raise TestFailure(f"{host} answered with an error: {event.data}")
                if Transcript.is_type(event.type):
                    return Transcript.from_event(event).text


async def run(app: subprocess.Popen, fixture: Path, expected: str) -> None:
    info = await wait_until_serving(app)
    program = info.asr[0]
    languages = {language for model in program.models for language in model.languages}
    if not program.installed or not {"en", "de"} <= languages:
        raise TestFailure(f"info does not offer an installed English and German model: {info}")
    print(f"  describe OK: {program.name} {program.version}")

    for host in ("127.0.0.1", "::1"):
        assert_transcript(await transcribe(host, fixture), expected, host)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path, nargs="?", default=DEFAULT_APP)
    parser.add_argument("--fixture", type=Path, default=DEFAULT_FIXTURE)
    parser.add_argument("--expect", type=str, default=DEFAULT_EXPECT)
    args = parser.parse_args()

    app_binary = args.app.resolve()
    if not app_binary.exists():
        print(
            f"App binary not found: {app_binary}\nBuild it with: pnpm tauri build", file=sys.stderr
        )
        return 1
    if asyncio.run(describe("127.0.0.1")) is not None:
        print(f"Something already serves Wyoming on port {PORT}. Stop it first.", file=sys.stderr)
        return 1

    app = subprocess.Popen(
        [str(app_binary)],
        env={
            **os.environ,
            "SAYTYPE_E2E_AUDIO": str(args.fixture),
            "SAYTYPE_E2E_MODE": "server",
        },
    )
    try:
        asyncio.run(run(app, args.fixture, args.expect))
    except (TestFailure, OSError, asyncio.TimeoutError) as e:
        print(f"Wyoming E2E FAILED: {e}", file=sys.stderr)
        return 1
    finally:
        terminate(app)
        subprocess.run(["pkill", "-f", f"{app_binary.parent}/transcribe-server"], check=False)

    print("Wyoming E2E passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
