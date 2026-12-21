# M3: typed IPC and error types

This milestone fixes finding 14 of the assessment ([01-assessment.md](01-assessment.md)). The window and the Rust shell
shared their data shapes by copy: every struct the shell sent had a TypeScript interface written by hand next to it.
States were free strings (`"running"`, `""`), and every command failed with a bare `String`. A field renamed on one
side compiled fine and showed up as a blank on screen.

## What changed

| Piece | Now | Where |
|---|---|---|
| Types the shell sends | Generated from the Rust types with [ts-rs](https://crates.io/crates/ts-rs) 12: 44 files, one per type, with the Rust doc comments. Covers the backend status, both setup progress events, updates, start-with-the-computer, dictation (its status, three events, the spotlight position and the config the window sends) and the whole hardware report and profile. | `src/lib/bindings/` (generated, committed) |
| States | Rust enums instead of strings: `RuntimeMode`, `StepStatus`, `ItemState`, `ExtrasStatus`, `ExtrasStage`, `CheckStatus`, `DownloadState`, `DictationPhase`. The background setup's empty `""` states became `idle` and `null`. | `backend.rs`, `updater.rs`, `dictation.rs` |
| Errors | Every command that can fail returns `CommandError { kind, message }`. `kind` is one of `invalid_input`, `unsupported`, `busy`, `offline`, `server` or `failed`. `message` is still written for people. Helpers that fail with a `String` turn into `failed` through `From`, and cloud failures become `offline` or `server`. | `src-tauri/src/error.rs` |
| The window's side | One `invoke` and one `listen` for the whole app. `invoke` turns a `CommandError` into a `ShellError` (an `Error` with `.kind`, whose `String(e)` is the message), so every existing `String(e)` and `e.message` keeps reading correctly. `listen` knows each event's payload type from its name. | `src/lib/ipc.ts` |
| Use of the kind | When setup fails as `unsupported` (a build made without its voice engine), the failure screen no longer offers a Try again that cannot work. It says what to do instead. | `stores/backend.ts`, `Onboarding.tsx` |
| Keeping them in step | `pnpm bindings` writes the types. `pnpm bindings:check` generates them into a temporary folder and fails if `src/lib/bindings` differs (for CI, in M5). A plain `cargo test` also rewrites them, through `.cargo/config.toml`. | `scripts/bindings.mjs`, `src-tauri/.cargo/config.toml` |

### Decisions

- **ts-rs, not tauri-specta.** ts-rs generates types only, from the serde attributes FireVoice already uses. It is
  stable (version 12) and adds no runtime code. tauri-specta would also generate the command functions, but its Tauri 2
  integration is still a release candidate and would rewrite how every command is registered. The command wrappers in
  `src/lib/*.ts` stay hand-written: they are a line each, and their argument and result types now come from the
  generated files.
- **The generated files are committed.** The frontend builds without a Rust toolchain (the web UI, `pnpm build`), and a
  change to them shows in review next to the Rust change that caused it.
- **Cloud stays untyped on purpose.** `cloud_*` passes through what FireVoice's server answers (the account, the
  licence), whose contract belongs to the server. Its TypeScript types in `src/lib/cloud.ts` stay hand-written. Its
  errors are typed like every other command's.
- **The HTTP API is not part of this.** The UI's types for the Python server's routes come from the server's OpenAPI
  and are unchanged.

## Tests

- Rust: `cargo test --workspace` passes: 60 core tests and 43 shell tests. The export tests write every binding, and
  `error::tests` checks the JSON shape the window receives.
- `pnpm bindings:check` passes. With one generated file edited by hand, it failed with "out of date: Tier.ts" and exit
  code 1, as intended.
- `pnpm typecheck` and `pnpm build` pass. Switching to the generated types surfaced six places that relied on the old
  shapes: dictation listeners with hand-written payload types, `""` states, and a local copy of the spotlight type. All
  six are fixed.
- Live, in the dev app on Windows, calling the shell from inside the real window (WebView2 debugging port):
  - `backend_info`, `backend_extras_status`, `system_overview`, `autostart_status`, `update_status`, `update_check` and
    `dictation_mics` answered in the generated shapes (`mode: "dev"`, `status: "idle"`, `stage: null`, `"skipped"`).
  - Errors came back as `{kind, message}` and became `ShellError`s. `cloud_open` with an unknown page and
    `update_download`/`update_install` with nothing pending gave `invalid_input`. `backend_setup` in a build without
    the engine gave `unsupported`. `String(e)` printed only the message each time.
  - Screens: Home, Settings → Startup (switched off and on again), Settings → This computer (and Refresh), and the
    unsupported-setup screen, which shows no Try again. Starting the engine again from the window brought Home back.
  - `dictation_configure` with the real settings returned the shell's status.

Not checked live: the macOS and Linux builds, where these types are the same but the shell was only type-checked.
