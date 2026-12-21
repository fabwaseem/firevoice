# Modernization roadmap and target architecture

Follows from [01-assessment.md](01-assessment.md) and [02-voicestudio-comparison.md](02-voicestudio-comparison.md).
The status table at the end is updated as each milestone lands.

## Principles

1. The app stays usable after every milestone. Nothing working is removed without its replacement in place.
2. Rust takes over what benefits from being native: things that must work before Python exists, while the window is
   hidden, or that guard the machine (supervision, hardware, downloads, configuration, security, setup).
3. Python stays where the models are. PyTorch engines keep their adapters and their own environments. The HTTP API
   stays in Python for now: 141 working routes are not rewritten for the sake of the language.
4. A feature is listed as supported only after it has run on that hardware. Estimates are labelled as estimates.
5. Every milestone ships with tests and documentation.

## Target architecture

```
+------------------------------------------------------------------------------------------------------------+
|  UI (React)                                                                                                |
|    typed commands and events (generated TypeScript)         HTTP + token to the API                        |
+----------------------+-----------------------------------------------------+-------------------------------+
                       |                                                     |
+----------------------v----------------------------+                        |
|  src-tauri  (thin: windows, tray, updater,        |                        |
|              dictation I/O, command handlers)     |                        |
+----------------------+----------------------------+                        |
                       |                                                     |
+----------------------v-----------------------------------------------------v-------------------------------+
|  firevoice-core  (Rust library, no Tauri dependency)                                                       |
|                                                                                                            |
|   hardware    what this computer is: CPU, memory, every GPU with real memory figures, acceleration         |
|               backends with the evidence for each, storage                                                 |
|   profile     low / mid / high from that report, with reasons; automatic, low-resource, balanced,          |
|               performance and custom modes                                                                 |
|   supervisor  owns the API server process: free port, per-launch token, health probe, restart budget,      |
|               graceful stop, whole-tree ownership on every system                                          |
|   setup       the first-run and update state machine (today in React), resumable                           |
|   download    one manager for runtime wheels, engines, models, the voice pack: segmented, resumable,       |
|               SHA-256 verified, cancellable, with byte-exact progress                                      |
|   catalog     one manifest for engines and models: sizes, hashes, pinned revisions, licences,              |
|               requirements, measured speeds                                                                |
|   config      one validated, versioned settings file with atomic writes                                    |
|   diagnostics structured logs, a diagnostics bundle                                                        |
|   engines     native engines behind one trait (phase 4), each in its own module                            |
+----------------------+-------------------------------------------------------------------------------------+
                       | spawns and supervises
+----------------------v----------------------------+      +-----------------------------------------------+
|  Python API server (FastAPI)                      +----->|  engine workers, one environment per engine   |
|  jobs, voices, projects, take validation          |      |  framed protocol, handshake, ping, idle unload|
+---------------------------------------------------+      +-----------------------------------------------+
```

### How each engine runs

| Kind | Runs as | Why |
|---|---|---|
| PyTorch TTS engines (all 17 today) | own venv, worker subprocess under `EnginePool` | conflicting dependency pins; a crash stays in its process |
| Whisper for transcription and take validation | moves out of the API process into a worker | a native crash must not take the API down; it can be unloaded |
| llama.cpp writing assistant | separate process over loopback HTTP (as today), supervised by the core | upstream ships a server binary; already SHA-256 pinned |
| whisper.cpp (dictation, phase 4) | in-process in the Rust core through bindings, if it measures well | no Python needed for dictation; Vulkan, Metal, CUDA |
| ONNX small TTS (phase 4) | in-process through ONNX Runtime bindings, if it measures well | a first voice without the Python runtime; DirectML, CoreML, CPU |

In-process native engines are isolated by a crash-safe boundary (a helper process if in-process proves unsafe); that
choice is made per engine from measurement, not assumed.

### IPC

- UI to core: Tauri commands and events with types generated from the Rust structs, replacing hand-mirrored
  interfaces.
- UI to API: HTTP on a random loopback port with a per-launch bearer token that the core generates and hands to the
  webview. The token never touches disk.
- Core to API server: process ownership plus `/health`.
- API server to workers: length-prefixed frames on a dedicated pipe (not stdout), with a ready handshake and ping.

## Phases

| Phase | Milestones | Acceptance |
|---|---|---|
| 1. Discovery | assessment, comparison, this roadmap | done |
| 2. Architecture | this document; refined per milestone | done |
| 3. Rust foundation | **M1** core crate + native hardware detection and profiles. **M2** supervisor: random port, token, health, restart, tree ownership, graceful stop. **M3** typed IPC and error types. **M4** config service. **M5** CI: Rust, backend and UI checks on every change. | each has unit tests; M2 has a kill-and-recover test; the app starts and renders after each |
| 4. Engines | one engine at a time: research upstream, single catalogue entry, adapter fixes (device selection, pinned revision, hashes), real inference test, benchmark, doc page. Order: kokoro, chatterbox family, omnivoice, voxcpm2, qwen3, dots, maya1, f5, sfx, separator, indextts, ming, moss, breeze. Then Whisper out of the API process; protocol revision; idle unload. Then native candidates (whisper.cpp, ONNX TTS). | an engine is "done" when it has rendered on this machine through the app, its numbers are recorded, and its page exists |
| 5. Hardware intelligence | recommendations driven by the native report; per-vendor paths as engines gain them | recommendation tests over recorded hardware fixtures |
| 6. Model management | download manager, catalogue manifest, verification, import, storage view | interrupted-download and bad-hash tests |
| 7. Onboarding | eight-step, skippable, resumable flow run by the core's setup state machine | first run from an empty profile on this machine |
| 8. Cross-platform | Linux and macOS passes: hotkeys, typing, secrets, process handling, copy | CI on three systems; what cannot be verified locally is listed as unverified |
| 9. Frontend | system and diagnostics pages, download manager, engine and model library, platform-correct copy | type check, component tests |
| 10. QA | full suites, real inference, recovery, upgrade from 2.0.3 | |
| 11. Release | signing, docs, release notes | |

## Risks and compatibility

| Risk | Handling |
|---|---|
| Only one machine to test on (Windows 11, RTX 5080) | Linux and macOS code is written against documented interfaces and unit-tested on parsers with recorded fixtures; live verification there needs CI runners or a tester and is marked unverified until then |
| Token and random port break external users of the API on 8787 | a setting keeps the fixed port for people who script against it; the token is still required |
| Upgrades from 2.0.3 | the runtime layout, data folder and settings keep their locations; the config service reads the old files |
| Native engines may not match PyTorch quality or speed | adopted only on measurement; the Python engines stay |
| AMD/Intel acceleration depends on upstream wheels | each path is offered only after it has run; until then the app says the card is not used and why |
| VoiceStudio is AGPL | ideas only, no code |

## Testing strategy

- **Rust**: unit tests per module; parsers tested on recorded outputs (`nvidia-smi`, `lspci`, `system_profiler`);
  supervisor tested against a stub server it can kill.
- **Backend**: the existing suite on the `null` engine, brought into CI with a per-test timeout.
- **Engines**: a real render per engine on this machine, recorded in the engine's page.
- **UI**: type check now; component tests for onboarding and the system page as they are rebuilt.
- **End to end**: first run from an empty profile; upgrade from 2.0.3; kill the server mid-render.

## Status

| Milestone | State | Notes |
|---|---|---|
| Phase 1 and 2 documents | done | |
| M1 native hardware detection and profiles | done | See [04-hardware-and-profiles.md](04-hardware-and-profiles.md). 50 Rust tests pass; the core type-checks for Windows, Linux x86-64 and both macOS targets. Checked in the running dev app on Windows (RTX 5080), every screen, with the onboarding run twice and three real renders. Measured live on Windows only. |
| M2 supervisor, port fallback, access token | done | See [05-backend-supervision-and-security.md](05-backend-supervision-and-security.md). The token is per installation, not per launch, so the user's own scripts keep working. 366 backend tests and 18 shell tests pass. Checked live on Windows: auth, DNS rebinding, crash restarts and their budget, port fallback, and no orphans after the app is killed. Process-group stopping on macOS and Linux is type-checked only. |
| M3 typed IPC and error types | done | See [06-typed-ipc.md](06-typed-ipc.md). 44 TypeScript types generated from the Rust types (ts-rs), string states replaced by enums, one `CommandError { kind, message }` for every command, and a check that fails when the generated types are stale. Checked live on Windows by calling every command from the real window. |
| M4 config service | done | See [07-config.md](07-config.md). Versioned settings files with migration, damaged-file recovery, downgrade safety and flushed atomic writes; the shell's settings moved to `shell.json` (migrated from 2.0's `autostart.json`); the performance mode is selectable and the engines start with its thread and copy limits. Checked live on Windows from a 2.0.3 config folder. |
| M5 CI | next | |
