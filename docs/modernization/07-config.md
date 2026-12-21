# M4: config service, and the performance mode the engines run with

This milestone fixes finding 17 of the assessment ([01-assessment.md](01-assessment.md)) for the native side: settings
files had no version, no migration, and no flush to the disk. It also does what M1 left for later
([04-hardware-and-profiles.md](04-hardware-and-profiles.md)): the performance mode can now be chosen, and the engines
are started with it.

## The config service (`firevoice-core/src/config.rs`)

A settings file is one JSON object with a `version` field. `Store<T>` loads and saves one. Each type `T` names its
version, its migration steps and its checks (`Settings` trait).

| Case | What happens |
|---|---|
| No file | The defaults, plus whatever step 0 of the migration brings over from older files. The new file is written. |
| Older version | Migrated one step at a time, then written back. |
| Newer version (a later FireVoice wrote it, then an older one was installed) | Read as far as this version understands it, and never written, so the newer FireVoice finds its settings intact. |
| Not valid JSON | Moved aside as `<name>.broken-<unix time>`, logged, and the defaults are used. One bad write cannot stop the app from starting, and nothing is deleted. |
| One field of the wrong type | That field takes its default. The others are kept. |
| Values out of range | Repaired by `validate`, and each repair is logged. |
| Not readable (permissions) | The defaults for this run. The file is not overwritten. |

Writes are atomic: the content goes to a temporary file in the same folder, which is flushed to the disk, then renamed
over the old file. On Unix the folder is flushed too. A crash at any moment leaves the old file or the new one.
`write_atomic_private` does the same for a file holding a secret: mode 600 on Unix from the moment it exists.

## What uses it

| File | Before | Now |
|---|---|---|
| `<app config>/shell.json` (new) | – | The shell's settings, version 1: `start_at_login` and `performance` (mode and custom limits). |
| `<app config>/autostart.json` | The startup choice, written over a temp file without a flush | Read once to migrate, then left in place, so going back to 2.0.x keeps working. |
| `<app config>/cloud.json` (account, encrypted secrets) | Temp file and rename, no flush, mode set after writing | `write_atomic_private` |
| `<app config>/cloud-queue.json` | Plain write | `write_atomic` |
| `<runtime>/installed.json` (the "runtime is complete" marker) | Plain write: a crash could leave half a marker | `write_atomic` |
| `<app local data>/api-token` | Plain write (mode 600 on Unix) | `write_atomic_private` |

The UI's own preferences (theme, Speak defaults) stay in the window's storage. The API server's settings stay in the
data folder, under the server's own rules. The crash report is still a plain write, because it is written inside the
panic handler, and a half-written report is ignored when it is read.

## The performance mode reaches the engines

Settings → This computer has a **Performance mode** picker: Automatic, Low resource, Balanced, Performance, Custom.
Custom has two fields: processor threads per engine, and copies of an engine at once. The choice is saved in
`shell.json`. Every time the shell starts the API server, it builds the profile for that mode on this hardware and
passes two limits:

| Variable | Effect |
|---|---|
| `FIREVOICE_CPU_THREADS` | Each engine process gets `OMP_NUM_THREADS`, `MKL_NUM_THREADS`, `OPENBLAS_NUM_THREADS` and `NUMEXPR_NUM_THREADS` set to it. A value the user set themselves wins. PyTorch sizes its thread pool from these when it starts. |
| `FIREVOICE_MAX_WORKERS` | The most copies of one engine that the engine pool starts. The pool's existing check against free graphics memory still applies on top. |

On a computer without a usable graphics card, Automatic means one copy of an engine at a time, and one core fewer
than the processor has. Before this milestone, an engine with two copies, such as Chatterbox, started two on the
processor, each using every core. The server reads the limits when it starts, so a new mode applies from the next
start. The panel says so when the running engine has different limits, and offers **Restart the voice engine**.
`BackendInfo.engine_limits` reports what the running server was given.

The API server still runs on its own without these variables, and then nothing changes. Someone running it directly
can set them by hand.

Not applied yet, and therefore not claimed anywhere: the graphics memory budget, the RAM budget, and "prefer quantized
weights". The profile computes them, but no engine reads them. The profile's reasons were reworded so that they only
describe what is applied. "Keeps to the small engines" became "half the processor, one engine at a time", because
nothing restricts which engines run.

## Tests

- **Core**: `cargo test --workspace` gives 70 core tests and 50 shell tests. New tests:
  - **config**, 10 tests: missing file, migration from a legacy file, version step, newer version left alone, damaged
    file kept aside, a single bad field, repairs, twenty updates leaving no temporary file, a stray temporary file from
    a crash, a private write.
  - **settings**, 4 tests: the 2.0 startup choice migrates, a first start without any file, zero limits, an unknown
    mode.
- **Backend**: three new pool tests.
  - The cap on copies holds, and the engine still speaks with one copy.
  - Missing or bad values change nothing.
  - The worker environment carries the thread limit, and a user's own `OMP_NUM_THREADS` wins.
- **The real PyTorch** in an installed engine environment (qwen): 8 threads by default, 3 with `OMP_NUM_THREADS=3`.
- **Live**, in the dev app on Windows, from the 2.0.3 config folder:
  - `autostart.json` set to off became `shell.json` version 1 with `start_at_login: false`. The old file stayed
    unchanged.
  - The Startup switch read off, and turning it on was saved to `shell.json`.
  - The backend started with "Auto mode: 7 processor threads, up to 2 engine copies". Choosing Low resource showed the
    profile at 4 threads and 1 copy, plus the restart notice. Restart the voice engine brought the server back with
    those limits, and the notice went away.
  - Custom with 999 threads showed 16, with the reason "999 threads were asked for; this processor has 16." Back on
    Automatic, the custom numbers were kept.
  - `cloud.json` was rewritten atomically and kept all of its keys. No temporary files were left.

Not checked live:
- Loading a multi-copy engine under the cap. The only installed engines with two copies needed more graphics memory
  than was free on the test machine, so the pool tests cover it.
- macOS and Linux, where the Unix branches were type-checked only.
