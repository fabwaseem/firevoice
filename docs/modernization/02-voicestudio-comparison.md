# FireVoice and VoiceStudio compared

VoiceStudio (`github.com/debpalash/voicestudio`) read at commit `9a4bdeb` (version 0.6.2-beta.1, 2026-12-20), from
its source rather than its README. FireVoice at v2.0.3. Nothing from VoiceStudio was executed.

## Two facts that shape everything below

1. **VoiceStudio is licensed AGPL-3.0-only, with a contributor licence agreement and a paid commercial licence.**
   FireVoice is MIT. No VoiceStudio code can be copied into FireVoice. Everything adopted here is an engineering idea,
   reimplemented from scratch.
2. **VoiceStudio is not a Rust application.** It is an Electron shell over a Python FastAPI backend with per-engine
   sidecar processes: the same shape as FireVoice. Its own repository notes say an earlier Tauri shell was removed.
   Rust survives there as a 10-file dictation helper. So "what VoiceStudio does better" is not about its language; a
   Rust core is something FireVoice would be doing beyond it.

## Side by side

| | FireVoice 2.0.3 | VoiceStudio 0.6.2-beta.1 |
|---|---|---|
| Licence | MIT | AGPL-3.0-only + CLA + commercial |
| Shell | Tauri 2, Rust (~4,100 lines) | Electron, TypeScript |
| Backend | Python FastAPI, 141 routes | Python FastAPI, ~58 routers |
| Size | ~17k lines of Python | 1,791 Python files, 5,285 files in all |
| State | JSON files + FLAC | SQLite with migrations |
| Local API auth | none, fixed port 8787 | no token on loopback, but origin, CSRF and browser guards; the renderer reaches it through a proxy in the main process |
| Port | fixed | probes for a free one |
| Backend supervision | none | auto-restart with a backoff budget, crash journal that can pin the device to CPU |
| Process containment | tree kill on Windows, single pid elsewhere (shell); job object / process group (workers) | job objects, process groups, parent-liveness everywhere |
| Engine isolation | every heavy engine in its own venv and process | many engines in-process in one venv; some sidecars |
| Sidecar protocol | JSON lines on stdout | length-prefixed frames, size cap, op allowlist, ready handshake, ping, deadlines |
| TTS engines | 17, curated and benchmarked against each other | ~25 including GGUF/ggml native binaries, MLX, ONNX |
| STT engines | faster-whisper | 12 (whisper.cpp, MLX, Parakeet, Moonshine, sherpa-onnx streaming…) |
| Accelerators | CUDA | CUDA (cu128 + cu126 for old cards), ROCm, MPS, MLX, Vulkan/Metal for GGUF |
| Take validation | every take scored by speech recognition, retaken, level-matched | not found |
| Idle unload | none | 600 s idle unload, one resident TTS engine, leases |
| VRAM budgeting | free memory read before load, LRU eviction, worker count fitted | advisory only |
| Model catalogue | spread over six Python modules | one YAML file, 66 entries, sizes and platforms |
| Model pinning | about half pinned | every repository pinned to a reviewed commit, licence registry checked in CI |
| Downloader | `snapshot_download` in a subprocess, folder-size progress | own 8-connection Range downloader, `.part` resume, hash check, cancel with rollback, mirrors |
| Runtime install | uv, pinned constraints, own torch downloader with SHA-256 | uv, frozen hash-pinned lock, torch variant by probe, mirrors |
| Hardware detection | NVIDIA via `nvidia-smi`; needs Python | broad capability probe with "why no GPU" notes; needs Python |
| Recommendations | scored by measured speed, memory and disk, with reasons | by platform tag only |
| Onboarding | one fixed setup, nothing skippable | runtime screen + 4-step wizard, model packs |
| Streaming TTS | real streaming on two engines | sentence-by-sentence |
| Dictation | native capture, live word commit, writing assistant | sherpa-onnx streaming, Rust helper |
| Platforms | Windows x64, Linux x64, macOS arm64 | the same plus experimental Windows Arm, Intel Mac (UI only), snap, AUR, Homebrew, Nix, Docker, mobile apps |
| Signing | updater signatures; macOS ad-hoc; Windows unsigned | Developer ID + notarization, SignPath (when secrets are set) |
| CI | manual release workflow only | 37 workflows, smoke matrices on three systems |
| Tests | ~250 backend, 10 Rust, 0 frontend | ~1,150 Python files, ~700 TS |

## 1. What VoiceStudio does better

- **Keeps the backend alive.** Restart with a backoff budget, a crash journal, parent-liveness and full process-tree
  ownership on every system.
- **Runs on more hardware.** ROCm, MPS, MLX, a legacy CUDA build for old NVIDIA cards, and native GGUF binaries over
  Vulkan and Metal mean AMD, Intel and Apple owners get acceleration.
- **Treats models as a supply chain.** Every repository pinned to a commit, a licence record per model, a downloader
  that verifies hashes and resumes, and never sends the user's token to a CDN.
- **A stricter sidecar protocol.** Framed messages, a handshake, pings and deadlines.
- **Frees memory by itself.** Idle unload and a single resident engine.
- **One catalogue file** with sizes and platforms.
- **Speech-to-text choice**, including a streaming recogniser that does not need a graphics card.
- **CI and signing.** Smoke tests on three systems for every change; notarized and signed builds.
- **A database with migrations** instead of loose JSON.

## 2. What FireVoice already does better

- **Output quality control.** Take validation and retakes; VoiceStudio has no equivalent.
- **Engine isolation.** Every heavy engine in its own environment; VoiceStudio runs many in one interpreter.
- **Recommendations with reasons**, from measured speed, memory and disk. VoiceStudio's are platform tags.
- **VRAM-aware loading**: free memory is read before a load, idle engines are evicted to make room, worker copies are
  fitted to what is free.
- **Real streaming** where the engine supports it.
- **A much smaller, native shell** (Tauri rather than Electron) with native audio capture.
- **A curated set of engines measured against each other**, instead of a long list of varying maturity (several of
  VoiceStudio's are behind environment variables or need a user-built runtime).
- **A permissive licence.**
- **Focused scope**: a codebase one person can hold in their head.

## 3. What FireVoice is missing

Supervision and restart; a free port and an authenticated local API; acceleration outside CUDA; a verified,
resumable model downloader with pinned revisions; a single catalogue; idle unload; a second speech-to-text engine
that runs without a graphics card; CI; signing; skippable, hardware-aware onboarding; a diagnostics view.

## 4. Architectural improvements worth adopting (reimplemented)

| Idea | How FireVoice takes it |
|---|---|
| Supervisor with a restart budget | in the Rust core, with health probes, so it works with the window hidden |
| Process-tree ownership everywhere | Windows job object and POSIX process group for the server, as the worker pool already does for workers |
| A capability probe that never raises and explains itself | natively in Rust, before any Python exists, so onboarding can use it from the first second |
| Framed sidecar protocol with handshake and ping | a protocol revision for `core/worker.py`, off stdout |
| Pinned revisions + hashes + licence registry | one catalogue manifest, checked in CI |
| Segmented, resumable, verified downloads | a Rust download manager shared by the runtime, engines, models and the voice pack |
| Idle unload with leases | in `EnginePool` |
| Torch build chosen by probe | from the Rust hardware report, replacing the `nvidia-smi -L` check |

## 5. Engineering practices worth adopting

CI on every change across three systems; a model-licence check in CI; documentation-drift checks; a written contract
between shell and backend; schema migrations for stored data.

## 6. What to do differently

- **Loopback trust.** VoiceStudio trusts loopback and adds origin and CSRF guards. FireVoice will use a per-launch
  random token held by the Rust core plus a random port: simpler, and it also stops other local programs.
- **Engines in-process.** VoiceStudio keeps many engines in the server's interpreter. FireVoice keeps one process
  per engine and moves the helper models (Whisper and the rest) out of the server too.
- **Breadth.** VoiceStudio integrates around 25 TTS and 12 STT engines, several unfinished. FireVoice adds an engine
  only when it has been run, measured and documented on the hardware it is offered on.
- **Recommendations.** Keep FireVoice's measured, reasoned scoring and feed it better hardware data, rather than
  platform tags.
- **Giant modules.** Both projects have multi-thousand-line files. FireVoice splits its own as each area is touched.
- **Mobile apps, MCP server, Docker images, plugin SDK**: out of scope.

## 7. Where FireVoice can go beyond both

- **A native core.** Hardware detection, supervision, downloads, configuration and setup in Rust: they work before
  Python is installed and while the window is hidden, and they are unit-testable without a GPU.
- **Native engines where a mature runtime exists.** Speech recognition through whisper.cpp and small TTS through
  ONNX Runtime can run in-process from Rust with Vulkan, Metal, DirectML or CUDA. That gives dictation and a first
  voice without a multi-gigabyte Python runtime, on any vendor's hardware. Each is adopted only after it has been run
  and measured (roadmap phase 4).
- **Recommendations that combine measured speed with real per-vendor memory figures**, with free VRAM read natively
  for every vendor on Windows.
- **Take validation on every engine**, including the native ones.
