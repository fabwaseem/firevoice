"""Connecting AI assistants (Claude, Cursor, Codex...) to FireVoice over MCP, the Model Context Protocol.

An assistant starts a small program and talks to it over standard input and output. That program is connector.txt, a
Python script that needs only the standard library. It is copied to <home>/connect/ with a note of where this server
answers, and run by the plain Python under FireVoice's environment, not by the environment's own: an assistant keeps it
running for days, and must not hold open what an update of FireVoice replaces. (It ships as .txt because a release build
compiles every .py of the package.)

What goes into the assistant's settings is only that command. The key stays where the desktop app keeps it.
"""
from __future__ import annotations

import json
import os
import sys
from pathlib import Path


def folder() -> Path:
    from . import paths
    return paths.home() / "connect"


def script() -> Path:
    return folder() / "firevoice_mcp.py"


def _write(f: Path, text: str) -> None:
    if f.exists() and f.read_text(encoding="utf-8") == text:
        return
    f.parent.mkdir(parents=True, exist_ok=True)
    part = f.with_name(f"{f.name}.{os.getpid()}.part")
    part.write_text(text, encoding="utf-8", newline="\n")
    os.replace(part, f)


def publish(port: int, needs_key: bool) -> None:
    """Put the connector in place and note where this server answers (called when the server starts)."""
    from . import __version__
    key = os.environ.get("FIREVOICE_TOKEN_FILE") if needs_key else None
    _write(script(), Path(__file__).with_name("connector.txt").read_text(encoding="utf-8"))
    _write(folder() / "connection.json", json.dumps({"url": f"http://127.0.0.1:{port}", "token_file": key or None, "version": __version__}))


def command() -> dict:
    """What an assistant has to run: {"command", "args", "ready"}. ready is False when the server's key was given by hand
    (not by the desktop app): the assistant then needs it as FIREVOICE_API_KEY."""
    try:
        c = json.loads((folder() / "connection.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        c = {}
    python = getattr(sys, "_base_executable", None) or sys.executable
    return {"command": str(python), "args": ["-I", "-X", "utf8", str(script())],
            "ready": script().exists() and bool(c) and (bool(c.get("token_file")) or not os.environ.get("FIREVOICE_API_KEY"))}
