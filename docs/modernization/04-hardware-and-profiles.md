# Hardware detection and performance profiles (M1)

The desktop shell now reads this computer's hardware natively, in Rust, and turns it into a performance profile. That profile
says which device the voice engines should run on and how much of the machine they may use. The code is in
`src-tauri/crates/firevoice-core`, a crate with no Tauri dependency, so it can be tested and reused on its own.

## What is read, and from where

| Part | Windows | Linux | macOS |
|---|---|---|---|
| CPU brand, cores, instruction sets (AVX2, AVX-512, NEON) | sysinfo + `is_x86_feature_detected!` | same | same |
| Memory, total and free | sysinfo | sysinfo | sysinfo |
| Disks, free space, SSD or HDD | sysinfo | sysinfo | sysinfo |
| Graphics adapters | DXGI: 64-bit dedicated memory, live budget, driver version, D3D12 support; software adapters marked virtual | `/sys/class/drm` (PCI vendor, AMD `mem_info_vram_*`), names from `lspci` | `system_profiler SPDisplaysDataType -json`; Apple Silicon reported as one unified-memory GPU |
| NVIDIA details | `nvidia-smi` query and banner (total/free memory, driver, CUDA version) | same | n/a |
| CUDA | from `nvidia-smi` | same | never |
| ROCm | never | an AMD card and `/opt/rocm` | never |
| Metal | never | never | every Mac (Apple Silicon or Intel) |
| Vulkan | `vulkan-1.dll` in System32 | `libvulkan.so.1` | never (MoltenVK is not assumed) |
| DirectML | a D3D12 adapter plus `DirectML.dll` | never | never |

Every backend is reported as available, unavailable or unknown, together with the evidence it was based on (the `detail`
field). `FIREVOICE_ACCELERATOR=cpu` or `=cuda` still overrides detection, as it did in 2.0.3.

The two `nvidia-smi` calls run in parallel with everything else. On the development machine (Ryzen 7 9800X3D, RTX 5080)
a full read takes about 230 ms warm and 490 ms cold in a release build. The shell reads it once on a background thread at
start, logs one summary line, and caches the result for 20 seconds.

## Profiles

| Tier | Needs |
|---|---|
| High-end | a usable GPU with at least 11 GiB of graphics memory, and at least 15 GiB RAM |
| Balanced | a usable GPU with at least 5.5 GiB of graphics memory, and at least 7.5 GiB RAM |
| Light | anything below, and every machine that runs the engines on the processor |

The limits sit a little under round numbers on purpose: a "12 GB" card reports about 11.9 GiB.

Modes: **Auto** uses the tier that was detected. **Low resource** forces Light limits. **Balanced** caps a High-end machine
at Balanced. **Performance** raises the limits but never goes beyond what the hardware supports. **Custom** takes the user's
numbers and clamps them to the hardware.

A profile has these parts:

- **device**: `cuda`, `mps` or `cpu`.
- **limits**: processor threads, a graphics memory budget, a RAM budget, how many engine copies may run at once, whether quantized weights are preferred, and which torch build to install.
- **reasons**: plain sentences saying why.
- **unused**: hardware that was found but will not be used, for example an AMD card.
- **warnings**: for example low RAM, graphics memory that is mostly taken by other programs, or no AVX2.

### Why Apple GPUs and AMD cards are reported but not used yet

The rule from the brief is to never claim compatibility that has not been measured. Today every engine runs on CUDA or on
the CPU. `EngineSupport::CURRENT` therefore says `mps: false`. A Mac gets the CPU path, with a reason that says so, and the
GPU is listed under "unused". Metal/MPS is switched on per engine during Phase 4, after that engine has actually been
measured on Apple Silicon. The profile code already handles it: on Apple Silicon the budget is two thirds of unified
memory. The same applies to ROCm, Vulkan and DirectML.

### Low-end machines

On a machine with no supported GPU and little RAM, the profile chooses the following, and the warnings say so in plain
words:

- the CPU,
- one physical core less than the machine has, so the system stays responsive (half the cores in Low resource mode),
- one engine copy at a time,
- quantized weights where an engine offers them,
- the CPU-only torch build on Windows and Linux, which is a much smaller download. macOS has only one torch build.

A processor without AVX2 also gets a warning that speech will be slow.

## Where it shows

- **Settings → This computer**: the tier, the device, the reasons, warnings and unused hardware, then processor, system,
  graphics and storage, and the acceleration backends that were found. A note says that "found" is not the same as "used".
- **Backend setup**: `has_nvidia()` (which chooses CUDA or CPU torch) now asks the native report instead of running
  `nvidia-smi -L` on its own.
- **Log**: one summary line at start, then notes and warnings.

The mode is not selectable in the UI yet. Nothing in the app consumes it until engine selection moves to the core (M3/M4).
A selector that changes nothing would be a placeholder.

## Tests

`cargo test --workspace` in `src-tauri` runs 40 tests in the core and 10 in the shell. They cover:

- parsing `nvidia-smi` output, including the "CUDA UMD Version" banner from driver 621;
- `lspci`, sysfs fixtures and `system_profiler` JSON that was recorded from real machines;
- vendor and virtual-adapter classification;
- every tier and mode boundary;
- clamping of Custom limits;
- the command timeout.

`cargo check -p firevoice-core --all-targets` is clean for `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`,
`aarch64-apple-darwin` and `x86_64-apple-darwin`.

`cargo run --release -p firevoice-core --example probe [mode]` prints the full report and profile as JSON.

## Checked in the running app (Windows, RTX 5080)

`pnpm tauri dev`, with the backend from this checkout (`backend/.venv` built by `scripts/dev-setup.mjs`).

- First-run onboarding, all five steps. It ran twice: once as a first run, and once again from Settings after a restart had
  unloaded the engine, so the real model load was exercised.
- Three real renders: two onboarding lines (Default voice, then Kylie) and the Speak script. The Speak script gave 13.4 s
  of audio in 8.8 s and passed the speech check. The engine stayed loaded afterwards.
- Every screen in the sidebar was opened: Home, Dictation, Speak, Projects, Dialogue, Dubbing, Voice changer, Sound,
  Transcribe, Tools, Voices, Styles, Dictionary, History, Jobs, Engines, Settings and Account.
- Settings → This computer: the values match the probe. Refresh re-reads them. The free-memory warning appears and
  disappears as engines load and unload.

Fixed during that check:

- The panel's description claimed engines are recommended from this profile. They are not yet, so it now says only what
  is true.
- The free graphics memory warning blamed "other programs". Most of that memory was FireVoice's own loaded engines.
- Onboarding showed RAM and disk in decimal GB ("66 GB RAM") while Settings and Windows use binary units ("62 GB"). It
  now shows them the same way.
- Onboarding's last step showed a fixed 50% bar and "less than a minute left" for minutes on a machine where everything
  was installed. The bar is gone (the spinner stays), the time estimate is only shown while a step that measures its
  progress is running, and the step's full explanation is no longer cut off.

Not checked by hand:

- Dictation needs someone speaking into a microphone and registers a system-wide hotkey.
- Dubbing, the voice changer and transcription were opened but not run with a file.

## Known limits

- Only the Windows path has been run on real hardware. The Linux and macOS paths are type-checked and tested on recorded
  output, not run live.
- Free graphics memory is a snapshot. It changes as other programs use the card.
- Intel Arc and AMD cards on Windows are detected with their memory, but no engine can use them yet.
