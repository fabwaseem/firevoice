# M2: backend supervision and API security

This milestone fixes the two critical findings of the assessment ([01-assessment.md](01-assessment.md), items 1 and 2):

1. The local API had no authentication in the desktop app. Any program on the computer, and any web page that could
   reach `127.0.0.1:8787`, could drive it. The ffmpeg setting accepted any file, which FireVoice would then run.
2. Nothing supervised the server. A crash was shown as "stopped unexpectedly" and nothing restarted it. On macOS and
   Linux, stopping it killed one process, which could leave engine workers holding graphics memory. A crash of the
   app itself left the server running, and a second copy of anything on 8787 stopped FireVoice from starting.

## What the app does now

> **Changed on 2026-12-23: no key on this computer.** The desktop app no longer makes or sends an access token, so scripts and
> AI assistants can call the API as it is. What the token did against web pages is done by the server itself: on a loopback
> address it refuses every request whose `Origin` is not this computer or the app's own window (403), next to the `Host`
> check. What is no longer covered: other programs, and other accounts signed in on the same computer, can use the API.
> A server on a network address still needs `--token`. The rows and checks about the token below describe how it was.

| Concern | Behaviour | Where |
|---|---|---|
| Access token | The shell makes a random 256-bit token once per installation and keeps it in `api-token` in the app's local data folder. On Unix the file is mode 0600. A missing or damaged file gets a new token. | `src-tauri/src/supervise.rs` |
| Passing the token | Through `FIREVOICE_API_KEY` in the backend's environment, which only this user can read, never on the command line, which every user can see (checked: it does not appear in the process's command line). | `backend.rs` `spawn` |
| Using the token | The UI gets it from `backend_info` and sends it on every request, audio URL, event stream and WebSocket. It is never written to the UI's local storage. Dictation (Rust) gets it with the server address. | `useBackendLifecycle.ts`, `stores/settings.ts` |
| Your own scripts | Settings → API shows the token, shortened, with a copy button that copies all of it. The examples there include it. | `ApiSection.tsx` |
| DNS rebinding | A server on a loopback address answers only `Host: 127.0.0.1`, `localhost` or `[::1]`, with any port. Any other name gets 400, and WebSockets are closed with 1008. | `server.py` `_LoopbackOnly` |
| ffmpeg setting | Only a program named `ffmpeg` or `ffmpeg.exe` is accepted. | `server.py` `system_settings` |
| Port | 8787 when it is free. When another program holds it, a free port the system picks; the UI follows the port the backend actually uses. | `supervise::choose_port`, `useBackendLifecycle.ts` |
| Crash restart | A watcher thread notices an exit within a second. It restarts after 1 s, 3 s, then 10 s, and allows at most 3 restarts in ten minutes. After that it leaves the backend stopped, writes why in `backend.log`, and the app says "FireVoice's voice engine keeps stopping". Try again there starts the engine again with a full budget. | `backend.rs` `watch`, `supervise::RestartBudget`, `Onboarding.tsx` |
| Pages after a restart | When a new backend process appears, or the engine answers again after being unreachable, every query is fetched again, so no page stays on "could not load". | `useBackendLifecycle.ts` |
| Stopping | Windows: `taskkill /T /F` on the tree, as before. macOS and Linux: the backend starts in its own process group. Stopping sends SIGTERM to the group, so the server stops its workers and frees their memory, waits up to 5 s, then sends SIGKILL to the group. | `backend.rs` `terminate` |
| The app dies | The shell passes its process ID as `FIREVOICE_PARENT_PID`. The server checks it every 2 s and exits when it is gone. Its engine workers already exit when the server is gone. | `server.py` `_exit_with`, `core/worker.py` |
| Logs | Log dialogs open at the newest lines, where the reason for a failure is. | `components/ui/log-text.tsx` |

### Decisions

- **One token per installation, not per launch.** The roadmap said per launch. But Settings → API invites people to
  call the engine from their own scripts and AI agents, and a token that changed on every start would break all of
  them. Both kinds protect against the same threat, other users and web pages, because the token stays in this
  user's own files and environment. A program running as the same user could read it either way.
- **Breaking change for API users.** Scripts that called the desktop app's engine without a token now get 401. They
  need the token from Settings → API. A server started by hand (`python -m firevoice.server`) still needs no token on
  localhost, as before.
- **The app always uses the engine it started.** Before, the app used whatever answered on 8787. A program there now
  makes FireVoice start its own engine on another port. An older or foreign server would not know the token, so the app
  could not have used it anyway.
- **The parent check runs in Python, not through a Windows job object.** The same check works on every system and has
  been reliable in the engine workers for a long time. A job object would only cover Windows.

## Tests

Automated:

- Backend: `test_loopback_only_refuses_other_host_names`, `test_host_name_parsing` and
  `test_ffmpeg_setting_takes_only_ffmpeg`, next to the existing `test_auth`. The full suite passed: 366 tests.
- Shell: 8 new tests in `supervise.rs` cover token creation, reuse, repair, uniqueness and shape, port choice, restart
  delays, the budget's limit, its window and its reset. A ninth test, the Unix file mode, runs only on Unix. All 18
  shell tests pass on Windows.
- The Unix-only code (`supervise.rs`, process groups, group signals) type-checks for Linux x86-64 and both macOS
  targets. The whole shell cannot be checked for those targets from Windows, because its GTK, D-Bus and Objective-C
  dependencies need those systems' native libraries.

Live, in the dev app on Windows:

| Check | Result |
|---|---|
| `/health` without a token | 200, `"auth": true` |
| An API route without a token, or with a wrong one | 401 |
| With the token, in the header or as `?token=` | 200 |
| `Host: evil.example` with the token | 400 |
| A cross-site `text/plain` POST from another origin | 401 |
| Setting `calc.exe` as ffmpeg | 400, "calc.exe is not ffmpeg" |
| A WebSocket without the token | 403 |
| The token in the backend's command line | not there |
| The backend process killed from outside | restarted after 1 s, answering within 4 s. Home refetched by itself. |
| Four crashes in ten minutes | three restarts, then stopped, with the "keeps stopping" screen and notes in the log. Try again brought it back. |
| Port 8787 held by another server | the backend started on port 56110; Home, Settings → API and a full Speak render all worked through it |
| The app force-killed with no engine loaded | the backend gone within 1 s |
| The app force-killed with Inferno loaded | the server and both worker processes gone within 2 s, and about 7.5 GB of graphics memory freed |

Not checked live: process-group stopping on macOS and Linux (Windows only here), and dictation through the token,
which needs someone speaking into a microphone. Dictation gets the token the same way the UI does.

## Bugs found and fixed during the checks

- After a restart, a page whose request failed while the engine was down kept showing "Could not load this page".
- The failure screen called an engine crash "Something stopped the setup".
- Try again on that screen re-ran the whole setup for every returning user, which reinstalls the backend, instead of
  starting the engine. In the dev build it failed outright with "This copy of FireVoice does not include its voice
  engine".
- Log dialogs opened at the oldest lines.
