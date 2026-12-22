/** Talking to the desktop shell: its commands and its events, typed by the Rust types they carry.
 *
 * The types in `./bindings` are generated from the shell's Rust types (`cd src-tauri && cargo test export_bindings`),
 * so a field renamed or a state added in Rust shows up here as a type error instead of as a blank on screen. */
import type { CommandError } from "./bindings/CommandError";
import type { DictationResultEvent } from "./bindings/DictationResultEvent";
import type { DictationStateEvent } from "./bindings/DictationStateEvent";
import type { DictationTextEvent } from "./bindings/DictationTextEvent";
import type { ErrorKind } from "./bindings/ErrorKind";
import type { ExtrasState } from "./bindings/ExtrasState";
import type { SetupEvent } from "./bindings/SetupEvent";
import type { SpotlightPosition } from "./bindings/SpotlightPosition";
import type { UpdateStatus } from "./bindings/UpdateStatus";

/** A command that failed. `String(e)` and `e.message` are the message the shell wrote for people; `kind` says what
 * sort of failure it was (offline, busy, unsupported...). */
export class ShellError extends Error {
  readonly kind: ErrorKind;
  constructor(e: CommandError) {
    super(e.message);
    this.name = "ShellError";
    this.kind = e.kind;
  }
  override toString() {
    return this.message;
  }
}

function isCommandError(e: unknown): e is CommandError {
  return typeof e === "object" && e !== null && typeof (e as CommandError).kind === "string" && typeof (e as CommandError).message === "string";
}

/** Run a shell command. A failure rejects with a ShellError (or, from Tauri itself, an Error with its text). */
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke: tauriInvoke } = await import("@tauri-apps/api/core");
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (e) {
    if (isCommandError(e)) throw new ShellError(e);
    throw e instanceof Error ? e : new Error(String(e));
  }
}

/** Every event the shell sends, with what it carries. */
export interface ShellEvents {
  "backend-setup": SetupEvent;
  "backend-extras": ExtrasState;
  "update-progress": UpdateStatus;
  dictation: DictationStateEvent;
  "dictation-text": DictationTextEvent;
  "dictation-result": DictationResultEvent;
  /** the microphone's loudness, 0..1, a few times a second while listening */
  "dictation-level": number;
  spotlight: SpotlightPosition;
  /** the window was asked to close while something is being made */
  "close-asked": null;
}

/** Listen to a shell event; resolves to a function that stops listening. */
export async function listen<E extends keyof ShellEvents>(event: E, cb: (payload: ShellEvents[E]) => void): Promise<() => void> {
  const { listen: tauriListen } = await import("@tauri-apps/api/event");
  return tauriListen<ShellEvents[E]>(event, (e) => cb(e.payload));
}
