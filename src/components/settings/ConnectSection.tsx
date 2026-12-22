import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Badge, Card, CardBody, CardHeader, Segmented } from "@/components/ui";
import { api } from "@/lib/api/client";
import { useHealth } from "@/lib/api/hooks";
import type { ConnectCommand } from "@/lib/api/types";
import { isMac } from "@/lib/platform";
import { CopyButton } from "./ApiSection";

type Assistant = "claude" | "code" | "cursor" | "vscode" | "codex";

const TABS: { value: Assistant; label: string }[] = [
  { value: "claude", label: "Claude" },
  { value: "code", label: "Claude Code" },
  { value: "cursor", label: "Cursor" },
  { value: "vscode", label: "VS Code" },
  { value: "codex", label: "Codex" },
];

const WHERE: Record<Assistant, string> = {
  claude: "In the Claude desktop app, open Settings, Developer, Edit Config. Paste this into the file that opens, save it, then quit Claude and open it again.",
  code: "Run this once in a terminal. FireVoice is then there in every project.",
  cursor: "Paste this into the file .cursor/mcp.json in your home folder (create it if it is not there).",
  vscode: "Open the command palette, choose “MCP: Open User Configuration” and paste this.",
  codex: "Add this to the file .codex/config.toml in your home folder.",
};

/** A command-line argument in quotes. Windows paths keep their backslashes; elsewhere the shell must not read into it. */
const quoted = (s: string) => (/^[\w./:\\-]+$/.test(s) && !s.includes("\\") ? s : isMac || s.startsWith("/") ? `'${s.replaceAll("'", `'\\''`)}'` : `"${s}"`);

function setup(kind: Assistant, c: ConnectCommand): string {
  const server = { command: c.command, args: c.args };
  if (kind === "code") return `claude mcp add --scope user firevoice -- ${[c.command, ...c.args].map(quoted).join(" ")}`;
  // a JSON string is a valid TOML string too
  if (kind === "codex") return `[mcp_servers.firevoice]\ncommand = ${JSON.stringify(c.command)}\nargs = [${c.args.map((a) => JSON.stringify(a)).join(", ")}]`;
  if (kind === "vscode") return JSON.stringify({ servers: { firevoice: { type: "stdio", ...server } } }, null, 2);
  return JSON.stringify({ mcpServers: { firevoice: server } }, null, 2);
}

/** Settings > API: let an AI assistant speak and transcribe with FireVoice (backend/src/firevoice/connect.py). */
export function ConnectSection() {
  const online = useHealth().isSuccess;
  const [kind, setKind] = useState<Assistant>("claude");
  const q = useQuery({ queryKey: ["connect-command"], queryFn: api.connectCommand, enabled: online, staleTime: 60_000, retry: false });
  const c = q.data;
  const text = c ? setup(kind, c) : "";
  const merge = kind === "claude" || kind === "cursor" || kind === "vscode";

  return (
    <Card>
      <CardHeader
        title="AI assistants"
        description="Let Claude, Cursor and others speak out loud, make audio files and transcribe recordings with FireVoice (over MCP). It all happens on this computer, while FireVoice is open."
        action={c?.ready ? <Badge tone="ok" dot>Ready to connect</Badge> : undefined}
      />
      <CardBody>
        {!online ? (
          <p className="text-[13px] text-muted">Start FireVoice's voice engine to see how to connect.</p>
        ) : q.isError ? (
          <p role="alert" className="text-[13px] text-warn">This version of the voice engine cannot connect assistants yet. Update FireVoice, then look here again.</p>
        ) : !c ? (
          <p className="text-[13px] text-muted">Loading…</p>
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <Segmented value={kind} onChange={setKind} options={TABS} size="sm" ariaLabel="Assistant" />
              <CopyButton text={text} what={kind === "code" ? "Command" : "Setup"} />
            </div>
            <p className="mt-2.5 text-[12.5px] leading-relaxed text-muted">
              {WHERE[kind]}
              {merge && " If the file already lists other servers, add only the “firevoice” part next to them."}
            </p>
            <pre
              tabIndex={0}
              aria-label="What to paste"
              className="mt-2 max-h-[260px] overflow-auto rounded-md border border-line bg-surface-2 p-3 font-mono text-[12px] leading-[1.55] whitespace-pre text-ink-2 outline-none focus-visible:ring-2 focus-visible:ring-fire/50"
            >
              {text}
            </pre>
            {!c.ready && (
              <p className="mt-2.5 text-[12.5px] text-warn">This voice engine was started by hand with a key (--token). Give the assistant that key as FIREVOICE_API_KEY.</p>
            )}
            <p className="mt-2.5 text-[12.5px] leading-relaxed text-muted">
              Then ask, for example, “Read this summary out loud” or “Transcribe the recording on my desktop”. The assistant can read recordings you point it to, and save new files; it never replaces one.
            </p>
          </>
        )}
      </CardBody>
    </Card>
  );
}
