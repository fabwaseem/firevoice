# FireVoice technical assessment

State of the codebase at v2.0.3 (commit `80791dd`), read from the source. This is the baseline the modernization
works from; see [02-voicestudio-comparison.md](02-voicestudio-comparison.md) and [03-roadmap.md](03-roadmap.md).

## 1. What FireVoice is today

A desktop app in three layers, each a separate process:

```
Tauri 2 shell (Rust, ~4,100 lines)          src-tauri/
  window, tray, updater, autostart, dictation (hotkey, cpal mic, typing), cloud account, sidecar install/start/stop
        |  spawns, logs to backend.log; the webview talks to it over HTTP on 127.0.0.1:8787
        v
Python API server (FastAPI, ~17,000 lines)  backend/src/firevoice/
  141 HTTP routes + 3 WebSockets; jobs, voices, projects, history, take validation, dictation, installer,
  hardware scoring; hosts Whisper, alignment, translation, watermark and quality models in-process
        |  one JSON object per line over stdin/stdout; audio as .npy files in a scratch folder
        v
Engine workers (one venv per engine family) backend/src/firevoice/core/
  19 adapters over PyTorch models, N copies per engine, supervised by EnginePool
```

The UI is React 19 + Vite 8 + Tailwind 4, with TanStack Query and zustand, and a hand-rolled design system on Radix.

## 2. What is good and must be kept

| Area | Why it is worth keeping |
|---|---|
| Per-engine venv isolation and `EnginePool` | Engines with conflicting torch/transformers pins never share an interpreter. Workers are restarted (3 tries, backoff), jobs retried, an out-of-memory reply backs the pool off, workers exit when the parent dies, kills take the whole tree. |
| Adapter contract and typed parameter catalog | `core/adapters/base.py` and `core/catalog.py` drive both validation and the UI's controls from one description. |
| Take validation | Every take is scored with speech recognition, retaken when wrong, level-matched and stitched (`synth.py`). This is FireVoice's quality differentiator. |
| Two-phase runtime install | Pinned constraints, a resumable SHA-256 checked torch download, a CPU/CUDA switch, panic-safe flags, plain-language errors with tests (`src-tauri/src/backend.rs`). |
| Native dictation | cpal capture, WebSocket streaming, a typist thread with clipboard rescue, wake phrase, a non-focusable overlay (`dictation.rs`). |
| `hardware.compat()` and `choose()` | Recommendations come with reasons a person can check, and an engine that cannot run is never downloaded. |
| Hardening already done | Constant-time token check, refusal to bind non-locally without a token, id and zip validation, atomic JSON writes for most stores, SHA-256 + resume for the voice pack and llama.cpp. |
| Release pipeline | Three platforms in one run, signed updates, dry run, source-protection checks, AppImage zsync. |
| Test suite that needs no GPU | About 250 backend tests run against a `null` engine with real worker processes. |

## 3. Weaknesses, by severity

### Critical

1. **The local API has no authentication in the desktop app, on a fixed port.** The shell starts the server on 8787
   with no token (`backend.rs:333-346`), and the settings store forces the token to empty. Any local process, and any
   web page that can reach `127.0.0.1`, can drive it. `PUT /api/v1/system/settings` accepts any existing file as
   `ffmpeg`, which is then executed (`server.py:518-536`, `audio.py:12-17`), so this is a local code-execution path.
   A second copy of anything on 8787 makes the backend fail to start.
2. **Nothing supervises the server.** Rust only calls `try_wait`. A crash is noticed by webview polling and shown as
   "stopped unexpectedly"; nothing restarts it. On macOS and Linux shutdown is `kill -9` of one pid, which can leave
   engine workers running with several GB of graphics memory.
3. **Orchestration lives in React.** Starting, updating, finishing setup, installing and loading the first engine are
   driven from webview effects (`useBackendLifecycle.ts`, `useFirstRunSetup.ts`). A hidden or throttled window, or a
   reload, stalls the setup.

### High

4. **Hardware detection needs Python first, and only understands NVIDIA.** Rust runs `nvidia-smi -L` and nothing
   else. The real report (`hardware.py`) is available only after the core runtime is installed, so onboarding cannot
   say anything about the computer for about a minute. Other cards are read through PowerShell's
   `Win32_VideoController`, whose memory figure is a 32-bit number (4 GB at most). macOS has no branch at all: an
   M-series Mac is treated as "no graphics card". Only GPU index 0 is ever considered.
5. **Acceleration is CUDA or nothing.** Device selection in every adapter is `cuda if available else cpu`; several
   hardcode `"cuda"`. There is no MPS, DirectML or ROCm path, so AMD, Intel and Apple hardware run a handful of
   engines on the processor.
6. **Engine metadata lives in six places and has drifted.** `registry.EngineSpec`, `catalog.EngineInfo`,
   `brands.BRANDS`, `installer.MANIFESTS`, `hardware.REQUIREMENTS` and adapter class attributes. VoxCPM2's memory is
   7.4 GB in one and 8.0 GB in another; its speed is 0.36 in one and 0.41 in another. `weights_gb` is read by the
   recommender and set by nothing, so every engine is assumed to need 3 GB of disk for weights.
7. **Weights are not verified.** "Installed" means the folder is non-empty with no `*.incomplete` file. About half
   the Hugging Face repositories are not pinned to a revision. Helper models (Whisper, WavLM, M2M100, SNAC, AudioSeal,
   RNNoise from a `master` branch) download implicitly on first use into the shared cache, unpinned.
8. **No automated gates.** There is no CI on pushes or pull requests. The 10 Rust tests are never run by any
   workflow, the backend suite is skipped in CI because it once hung, and the frontend has no tests or lint.

### Medium

9. **The API process hosts heavy models.** Whisper, alignment, translation, watermarking and quality scoring run
   inside the server, so a native crash in any of them takes down every job, and Whisper is never unloaded.
10. **Worker protocol fragility.** JSON goes over stdout, so a native library printing to fd 1 corrupts it; a reply
    without an id is accepted for any pending request; every "cuda error" is classified as out-of-memory; the
    per-voice conditioning cache is unbounded.
11. **No idle eviction, partial cancellation.** Engines leave memory only when another one needs room. A running
    take can be cancelled only on the two streaming engines.
12. **Audio path overhead.** One ffmpeg process per resample, encode or tempo change; streaming audio is base64 in
    SSE; speech-recognition resampling is linear interpolation with no anti-aliasing filter.
13. **Install progress is estimated** from folder sizes and from uv's human-readable lines; cancelling an install
    does not kill the child tree.
14. **Untyped IPC.** Rust structs and TypeScript interfaces are mirrored by hand; states are strings; errors are
    `String`.
15. **Onboarding is all-or-nothing.** Nothing can be skipped, the engine cannot be chosen, the install location
    cannot be chosen, and the total download size is not shown up front.
16. **Cross-platform gaps.** `modifiers_down()` always answers false outside Windows; no Wayland path for the hotkey
    or typing; account tokens are a plain file outside Windows; error text and UI copy assume Windows ("Windows would
    not let FireVoice…", `ffmpeg.exe`, `Ctrl+V`, Ctrl-based default hotkeys on macOS); Windows installers are not
    Authenticode signed; the uninstall cleanup exists only for NSIS.
17. **Persistence** has no fsync, no schema versions or migrations, in-process locks only, and non-atomic job
    output and install-marker writes.
18. **Large modules.** `service.py` 2,754 lines, `server.py` 2,144, `dictation.rs` 1,221, `backend.rs` 1,075.
19. **Diagnostics** are a log tail. No hardware page, no diagnostics bundle, no logging configuration in the Python
    package (stderr only).

## 4. Engine inventory

All run as worker subprocesses unless noted. "CPU" means the engine has a measured or estimated speed on a processor
in `hardware.REQUIREMENTS`; everything else needs an NVIDIA card today.

| Engine (FireVoice name) | Task | Upstream | Venv | Streaming | CPU | Notes |
|---|---|---|---|---|---|---|
| kokoro (Spark) | preset voices | `kokoro` 0.9.4 | kokoro | no | yes, 0.25 s/s measured | the universal fallback |
| chatterbox-turbo (Flash) | clone | `chatterbox-tts` | main | no | 2.1 s/s measured | uses an internal API of the library |
| chatterbox (Torch) | clone | `chatterbox-tts` | main | no | 3.4 s/s measured | |
| chatterbox-vc (Mirage) | voice conversion | `chatterbox.vc` | main | no | estimate | defaults to `"cuda"` |
| omnivoice (Flare) | clone, design | `omnivoice` 0.2.1 | omnivoice | no | no | CC-BY-NC |
| f5 (Flicker) | clone | `f5-tts` 1.1.22 | f5 | no | no (17x slower) | CC-BY-NC, weights on first load |
| qwen3-tts (Beacon), -design (Forge) | clone / design | `qwen-tts` 0.1.1 | qwen | no | no | |
| voxcpm2 (Inferno) | clone, design, instruct | `voxcpm` 2.0.3 | voxcpm | yes | no | CUDA only (triton) |
| dots (Hearth) | clone | `dots-tts` 0.3.1 | dots | no | no | |
| maya1 (Phoenix) | design, tags | transformers + SNAC | maya1 | no | no | SNAC unpinned |
| indextts2 / indextts25 | clone, emotion | git checkout, pinned | indextts | no | no | non-commercial, runs repository code |
| ming (Candle) | clone, design, tags | git checkout, pinned | ming | no | no | runs repository code |
| moss (Magma) | clone | transformers `trust_remote_code` | moss | no | no | 14 GB |
| breeze (Smoulder) | clone, design | manual clone | breeze | no | no | not installable from the app; least verified |
| audioldm2 (Crackle) | sound effects | diffusers | sfx | no | no | CC-BY-NC-SA |
| musicgen (Bonfire) | music | transformers | sfx | per pass | estimate | CC-BY-NC |
| separator (Crucible) | separation, denoise | `audio-separator` | separator | no | estimate | |

In the server process: faster-whisper (`large-v3-turbo` on CUDA, `base.en` otherwise) for transcription, take
validation and dictation; wav2vec2 alignment; resemblyzer diarization; WavLM similarity; M2M100 translation; AudioSeal
watermark. As a separate process: llama.cpp server (Vulkan build, SHA-256 pinned) with Qwen3-4B for the writing
assistant, on Windows and Linux only.

## 5. Platform support as built

| | Windows x64 | Linux x64 | macOS Apple Silicon |
|---|---|---|---|
| Installer | NSIS, MSI (unsigned) | AppImage, deb, rpm | dmg (ad-hoc signed) |
| NVIDIA | CUDA 12.8 | CUDA 12.8 | n/a |
| AMD / Intel GPU | CPU only | CPU only | n/a |
| Apple GPU | n/a | n/a | not used (CPU only) |
| Dictation hotkey and typing | yes | X11 only | yes, needs Accessibility |
| Writing assistant | yes (Vulkan) | yes (Vulkan) | no build |
| Secrets at rest | DPAPI | plain file | plain file |

Not built: Intel Mac, Windows on Arm, Linux on Arm.

## 6. Baseline measurements

Taken on the development machine before any change, so later milestones have something to compare with.

| What | Result |
|---|---|
| Rust shell, clean debug build + tests | 1 m 00 s, 10 tests pass |
| Rust tests in CI | not run |
| Backend tests in CI | not run |
| Time before onboarding can describe the computer | after the core Python install (about a minute on a fast connection) |

Runtime numbers (startup, time to first audio, memory) need an installed runtime and are recorded per milestone in
[03-roadmap.md](03-roadmap.md) as they are measured.
