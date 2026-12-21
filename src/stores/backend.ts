import { create } from "zustand";
import { backend, inTauri, localPort, type BackendInfo, type ExtrasState, type SetupEvent } from "@/lib/backend";
import type { ErrorKind } from "@/lib/bindings/ErrorKind";
import { ShellError } from "@/lib/ipc";
import { useSettings } from "./settings";

const kindOf = (e: unknown): ErrorKind | null => (e instanceof ShellError ? e.kind : null);

type Phase = "idle" | "starting" | "needs-setup" | "needs-update" | "setting-up" | "failed";

interface BackendState {
  info: BackendInfo | null;
  phase: Phase;
  setup: SetupEvent | null;
  error: string | null;
  /** what sort of failure `error` is, when the shell said (`unsupported`: trying again cannot help) */
  errorKind: ErrorKind | null;
  /** the background half of the setup (torch and the voice libraries), installed while the app is usable */
  extras: ExtrasState | null;
  /** start() has handed the process over (so a "not running" answer now means it exited) */
  launched: boolean;
  /** the user asked to stop it, so its exit is not a crash */
  stopRequested: boolean;
  refresh: () => Promise<BackendInfo | null>;
  start: () => Promise<void>;
  stop: () => Promise<void>;
  runSetup: () => Promise<void>;
  /** Start (or resume) the background setup; does nothing when everything is installed. */
  finishSetup: () => Promise<void>;
  set: (p: Partial<BackendState>) => void;
}

let listening: Promise<void> | null = null;

/** Listen to both setup event streams, once, and pick up a background setup already running (a reloaded window). */
function listen(set: (p: Partial<BackendState>) => void, get: () => BackendState) {
  listening ??= (async () => {
    await backend.onSetup((ev) => {
      // the closing event does not know how many steps this run had: keep the count the run reported
      const steps = ev.status === "running" ? ev.steps : (get().setup?.steps ?? ev.steps);
      set({ setup: { ...ev, steps, step: ev.status === "done" ? steps : ev.step } });
      if (ev.status === "done") {
        void get().refresh().then(() => get().start());
      } else if (ev.status === "failed") {
        set({ phase: "failed", error: ev.error ?? "Setup did not finish. Please try again." });
      }
    });
    await backend.onExtras((ev) => {
      const was = get().extras?.status;
      set({ extras: ev });
      if (ev.status === "done" && was !== "done") void get().refresh();
    });
    const now = await backend.extrasStatus().catch(() => null);
    if (now?.status) set({ extras: now });
  })();
  return listening;
}

export const useBackend = create<BackendState>()((set, get) => ({
  info: null,
  phase: "idle",
  setup: null,
  error: null,
  errorKind: null,
  extras: null,
  launched: false,
  stopRequested: false,
  set: (p) => set(p),
  refresh: async () => {
    if (!inTauri()) return null;
    void listen(set, get);
    try {
      const info = await backend.info();
      const prev = get();
      set({ info });
      // A managed backend that exits on its own is reported right away instead of after the start timeout, unless the
      // app is starting it again (it only gives up after a few crashes in a row, and then this reports it).
      if (!info.running && !info.restarting && !info.setup_running && !prev.stopRequested) {
        if (prev.phase === "starting" && prev.launched) {
          set({ phase: "failed", launched: false, error: "FireVoice's voice engine stopped while starting. The log usually says why." });
        } else if (prev.phase === "idle" && prev.info?.running) {
          set({ phase: "failed", launched: false, error: "FireVoice's voice engine stopped unexpectedly. The log usually says why." });
        }
      }
      return info;
    } catch (e) {
      set({ error: String(e) });
      return null;
    }
  },
  start: async () => {
    const port = localPort(useSettings.getState().serverUrl) ?? 8787;
    set({ phase: "starting", error: null, errorKind: null, launched: false, stopRequested: false });
    try {
      // stays "starting" until /health answers (BackendManager watches that)
      const info = await backend.start(port);
      set({ info, launched: true });
    } catch (e) {
      set({ phase: "failed", error: String(e), errorKind: kindOf(e) });
    }
  },
  stop: async () => {
    set({ stopRequested: true, launched: false });
    try {
      set({ info: await backend.stop() });
    } catch (e) {
      set({ error: String(e) });
    }
  },
  runSetup: async () => {
    await listen(set, get);
    set({ phase: "setting-up", error: null, errorKind: null, setup: { step: 0, steps: 3, message: "Starting…", status: "running", error: null } });
    try {
      await backend.setup();
    } catch (e) {
      set({ phase: "failed", error: String(e), errorKind: kindOf(e) });
    }
  },
  finishSetup: async () => {
    await listen(set, get);
    try {
      await backend.finishSetup();
    } catch (e) {
      set({ extras: { ...(get().extras ?? emptyExtras), status: "failed", error: String(e) } });
    }
  },
}));

const emptyExtras: ExtrasState = {
  status: "idle",
  stage: null,
  message: "",
  error: null,
  items: [],
  done_bytes: 0,
  total_bytes: 0,
  bytes_per_sec: 0,
  progress: 0,
};
