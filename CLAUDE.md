# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Saytype is a macOS menu bar app for push-to-talk speech-to-text. Hold the Right Command key to record, release to transcribe and insert text at the cursor position. Runs entirely offline using Apple Silicon ML.

## Development Commands

```bash
# Development (hot reload for frontend, requires restart for Rust changes)
# Builds the Python sidecar first if src-tauri/binaries has none for this host
pnpm tauri dev

# Production build (creates Saytype.app)
pnpm tauri build

# Rebuild Python sidecar (after changing sidecar/)
cd sidecar && ./build.sh
```

No external dependencies required - uses native CPAL for audio recording.

Post-processing calls Apple's Foundation Models through `src-tauri/swift/foundation_models.swift`,
which `build.rs` compiles when the SDK has FoundationModels (Xcode 26 or later). Without it the
build still works and post-processing reports itself unsupported; CI sets
`SAYTYPE_REQUIRE_FOUNDATION_MODELS=1` so a release can't ship that way.

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                        Recording Flow                            │
├─────────────────────────────────────────────────────────────────┤
│ Hotkey (Right Cmd)  →  CPAL recording  →  Sidecar (Parakeet)    │
│      hotkey/              audio.rs          transcriber.rs      │
│                                                 ↓               │
│ Clipboard paste  ←  Tauri emit  ←  Post-processing (optional)   │
│  text_insertion/    hotkey/recording.rs  post_processing.rs     │
│                          ↓                                      │
│                   Frontend event (useRecording.ts)              │
└─────────────────────────────────────────────────────────────────┘
```

### Server mode

A Mac in Server mode keeps the hotkey off and serves transcription on one TCP port (8765 by
default) with the Wyoming protocol, the same protocol Home Assistant's Assist uses for
speech-to-text. `wyoming.rs` in the Rust app owns that port and passes each utterance to the
sidecar over the same stdin/stdout pipe Local mode uses. Saytype in Client mode (the only mode on
Windows) and Home Assistant are both plain Wyoming clients of it.

The server also holds the only copy of History, Words, voice examples and the trained head. Every
History and Words command goes through `store.rs`: it runs locally in Local and Server mode, and in
Client mode it is sent to the server as a `saytype-<command>` event on the same port, answered with
`saytype-result`. A client's History and Words pages therefore show and edit the server's data,
and a client keeps no History of its own. Clients hold one `saytype-subscribe` connection open to
hear about changes. Server mode keeps History only once it is turned on (`server_history`), with
the sending device's name or address on each entry. Nothing on the port is authenticated.

### Three-Process Architecture

1. **Tauri/Rust** (`src-tauri/src/`) - System integration layer
   - Hotkey capture via macOS CGEventTap (runs on dedicated CFRunLoop thread)
   - Audio recording via native CPAL (16kHz WAV output)
   - Text insertion via clipboard + synthetic ⌘V (CGEvent), clipboard restored after
   - Sidecar lifecycle management via stdin/stdout JSON IPC

2. **Python Sidecar** (`sidecar/`) - ML inference
   - Parakeet MLX model for offline transcription
   - Keeps model loaded in memory between requests
   - Protocol: `{"command": "transcribe", "audio_path": "..."}` → `{"success": true, "text": "..."}`

3. **React Frontend** (`src/`) - Settings UI only
   - Event-driven state via Tauri emit/listen (`recording-started`, `transcription-complete`)
   - Onboarding flow for permission setup
   - No audio/transcription logic—purely display

### Key Rust Modules

| Module | Responsibility |
|--------|---------------|
| `lib.rs` | AppState, Tauri commands, app setup/builder |
| `hotkey/` | Hotkey detection per platform, and the record → transcribe → paste pipeline in `recording.rs` |
| `transcriber.rs` | Routes transcription to the local sidecar or a remote server, starts the listener in Server mode |
| `wyoming.rs` | Wyoming protocol: the Server mode listener that Home Assistant and Saytype clients talk to, and the client |
| `audio.rs` | CPAL audio capture, sample rate conversion |
| `sidecar.rs` | Sidecar spawn, JSON IPC, cross-platform binary lookup |
| `text_insertion/` | Clipboard save/restore and ⌘V per platform, permission checks |
| `post_processing.rs` | Optional transcript rewrite before paste, prompts, falls back to raw text |
| `tray.rs` | Menu bar icon, recording state indicator |
| `updater.rs` | Background update check/download from GitHub releases, install on restart or quit |
| `vocab.rs` | Custom words, the user's voice examples, background training via `transcribe-server --train` |
| `history.rs` | Last 50 dictations with audio, the source of voice examples |
| `store.rs` | The History and Words commands, run here or on the server, and change notifications |

### State Management

Rust side uses `Arc<Mutex<T>>` for thread-safe shared state:
```rust
pub struct AppState {
    pub is_recording: Arc<Mutex<bool>>,
    sidecar: std::sync::Mutex<SidecarStatus>,
}
```

Frontend uses `useRecording` hook subscribing to Tauri events.

## Platform-Specific Code

This app is macOS-only with heavy use of:
- `CGEventTap` for global hotkey capture
- `AXIsProcessTrusted()` for accessibility permission checks
- `afplay` for system sounds
- `CGEventPost` for ⌘V simulation

Sidecar binary naming follows Tauri convention: `transcribe-server-{arch}-apple-darwin`

## Permissions Required

- **Microphone**: Requested programmatically via `request_microphone_permission()`
- **Accessibility**: Must be manually enabled (opens System Preferences, user toggles)

## Testing

```bash
pnpm test           # Rust unit tests
pnpm e2e:sidecar    # Sidecar E2E — needs sidecar/build.sh to have run
pnpm e2e:app        # Bundled app E2E — needs pnpm tauri build to have run
pnpm e2e:wyoming    # Server mode E2E — needs pnpm tauri build and pip install wyoming
pnpm screenshots <dir>  # Settings screenshots against a mocked backend, as attached to each release
```

All E2E suites transcribe `tests/fixtures/hello.wav` (generated with macOS
`say`) and assert the transcript, ignoring case and punctuation.

- `tests/e2e/sidecar_e2e.py` runs the *frozen* sidecar binary in every mode
  the Rust side speaks: `--transcribe`, stdin/stdout IPC, and
  `--train` followed by IPC with `--vocab-dir`. This is where PyInstaller
  breakage surfaces.
- `tests/test_tdt_loss.py` checks the training loss against brute force; run it
  with `sidecar/venv/bin/python`.
- `tests/e2e/app_e2e.sh` runs the real bundled app via the headless harness in
  `src-tauri/src/e2e.rs`, covering sidecar lookup inside `Saytype.app`, spawn,
  the ready handshake, and the Rust ↔ Python round trip.
- `tests/e2e/wyoming_e2e.py` runs the bundled app in Server mode and talks to it
  with the `wyoming` Python library Home Assistant uses, over IPv4 and IPv6, then
  reads and edits History and Words through the `saytype-` events. It gives the
  app a temporary home folder, so it never touches this machine's own data.

The headless harness is driven by env vars — `SAYTYPE_E2E_AUDIO` enables it,
`SAYTYPE_E2E_EXPECT` asserts the transcript, `SAYTYPE_E2E_MODE` pins local vs
client vs server, `SAYTYPE_E2E_TIMEOUT_SECS` bounds the run. In server mode the
harness transcribes nothing itself and serves until it is killed.

Custom words train the decoder and joint on `say` speech of each word, cached
per word under `vocab/cache`, and the serving sidecar swaps the resulting
`vocab/head.safetensors` in before each transcription.

Not covered automatically: the hotkey capture and clipboard-paste layers need
TCC permissions and a real input device, so they stay manual — test via the
Settings UI General page ("Test recording", "Test sidecar").
Post-processing needs Apple Intelligence, which CI runners don't have, so test it
via "Try it" on the Post-processing page.
