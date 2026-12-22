"""The connector for AI assistants: the real script, run and spoken to as an assistant does, against a stand-in FireVoice."""
import json
import os
import queue
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest

from firevoice import connect

NEW = {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}}


class _FireVoice(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _say(self, status, body, headers=()):
        self.send_response(status)
        for k, v in headers:
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.server.seen.append((self.path, self.headers, b""))
        voices = [{"voice_id": f"v{i}", "name": f"Voice {i}", "gender": "female", "language": "en", "default": i == 5} for i in range(40)]
        self._say(200, json.dumps({"voices": voices} if "voices" in self.path else {"styles": [{"name": "calm"}]}).encode())

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        self.server.seen.append((self.path, self.headers, body))
        if self.server.key and self.headers.get("Authorization") != f"Bearer {self.server.key}":
            return self._say(401, b"{}")
        if self.path == "/api/v1/stt":
            return self._say(200, json.dumps({"text": "hello there", "words": [
                {"word": "hello", "speaker": "Speaker 1"}, {"word": "there", "speaker": "Speaker 2"}]}).encode())
        text = json.loads(body)["text"]
        if text == "wait":
            self.server.waiting.set()
            self.server.gone.append(self.connection.recv(1))      # b"": the connector hung up
            return None
        if text == "bad":
            return self._say(404, b'{"error": {"code": "not_found", "message": "unknown voice"}}')
        return self._say(200, b"AUDIO", [("X-Duration", "1.5"), ("X-License", "Apache-2.0")])


class Assistant:
    def __init__(self, env):
        c = connect.command()
        self.p = subprocess.Popen([sys.executable, *c["args"]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
        self.lines, self.n = queue.Queue(), 0
        threading.Thread(target=lambda: [self.lines.put(json.loads(x)) for x in self.p.stdout], daemon=True).start()

    def tell(self, msg):
        self.p.stdin.write((msg if isinstance(msg, str) else json.dumps({"jsonrpc": "2.0", **msg})).encode() + b"\n")
        self.p.stdin.flush()

    def ask(self, method, meta=NEW, **params):
        self.n += 1
        self.tell({"id": self.n, "method": method, "params": {**params, **({"_meta": meta} if meta else {})}})
        r = self.lines.get(timeout=15)
        assert r["id"] == self.n and r["jsonrpc"] == "2.0"
        return r.get("result") or r["error"]

    def call(self, name, **args):
        r = self.ask("tools/call", name=name, arguments=args)
        return r["content"][0]["text"], r["isError"]


@pytest.fixture()
def fv(tmp_path, monkeypatch):
    server = ThreadingHTTPServer(("127.0.0.1", 0), _FireVoice)
    server.seen, server.gone, server.waiting, server.key = [], [], threading.Event(), None
    threading.Thread(target=server.serve_forever, daemon=True).start()
    monkeypatch.setenv("FIREVOICE_HOME", str(tmp_path / "home"))
    connect.publish(server.server_address[1], False)
    yield server
    server.shutdown()
    server.server_close()


@pytest.fixture()
def bot(fv, tmp_path):
    (tmp_path / "user" / "Music").mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if k != "FIREVOICE_API_KEY"}
    a = Assistant({**env, "USERPROFILE": str(tmp_path / "user"), "HOME": str(tmp_path / "user")})
    yield a
    a.p.stdin.close()
    assert a.p.wait(timeout=10) == 0                      # it ends when the assistant closes it
    a.p.stdout.close()
    a.p.stderr.close()


def test_the_current_protocol(bot):
    d = bot.ask("server/discover")
    assert d["supportedVersions"] == ["2026-07-28"] and d["resultType"] == "complete" and d["capabilities"] == {"tools": {}}
    assert d["_meta"]["io.modelcontextprotocol/serverInfo"]["name"] == "firevoice"
    t = bot.ask("tools/list")
    assert [x["name"] for x in t["tools"]] == ["speak", "stop_speaking", "create_audio", "transcribe", "list_voices", "list_styles"]
    assert t["ttlMs"] > 0 and t["cacheScope"] == "public"
    wrong = bot.ask("tools/list", meta={**NEW, "io.modelcontextprotocol/protocolVersion": "1999-01-01"})
    assert wrong["code"] == -32022 and wrong["data"] == {"supported": ["2026-07-28"], "requested": "1999-01-01"}
    assert bot.ask("tools/list", meta=None)["code"] == -32602                                # neither generation
    assert bot.ask("prompts/list")["code"] == -32601
    assert bot.ask("tools/call", name="format_disk")["code"] == -32602


def test_the_protocol_with_a_handshake(bot):
    r = bot.ask("initialize", meta=None, protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "x", "version": "1"})
    assert r["protocolVersion"] == "2025-06-18" and r["serverInfo"]["name"] == "firevoice" and "speak" in r["instructions"]
    bot.tell({"method": "notifications/initialized"})
    t = bot.ask("tools/list", meta=None)
    assert len(t["tools"]) == 6 and "resultType" not in t
    assert bot.ask("tools/call", meta=None, name="list_styles")["content"][0]["text"] == "calm"
    assert bot.ask("initialize", meta=None, protocolVersion="2031-01-01")["protocolVersion"] == "2025-11-25"


def test_nonsense_does_not_end_it(bot):
    bot.tell("{nope")
    assert bot.lines.get(timeout=10)["error"]["code"] == -32700
    bot.tell("[1]")
    assert bot.lines.get(timeout=10)["error"]["code"] == -32600
    bot.tell({"id": None, "method": "tools/list"})
    assert bot.lines.get(timeout=10)["error"]["code"] == -32600
    assert bot.call("list_voices", limit=2)[0].splitlines()[0].startswith("v5: Voice 5")     # the default voice first


def test_audio_files_are_made_and_never_replaced(fv, bot, tmp_path):
    text, bad = bot.call("create_audio", text="Hello: my / friend?", voice="v1")
    f = tmp_path / "user" / "Music" / "FireVoice" / "Hello my friend.mp3"
    assert not bad and str(f) in text and "1.5 seconds" in text and "Apache-2.0" in text and f.read_bytes() == b"AUDIO"
    assert json.loads(fv.seen[-1][2]) == {"text": "Hello: my / friend?", "format": "mp3", "voice": "v1"}
    mine = tmp_path / "mine.wav"
    mine.write_bytes(b"precious")
    text, bad = bot.call("create_audio", text="hi", save_to=str(mine))
    assert not bad and mine.read_bytes() == b"precious" and (tmp_path / "mine 2.wav").read_bytes() == b"AUDIO"
    assert json.loads(fv.seen[-1][2])["format"] == "wav"
    for args, say in (({"text": "x", "save_to": str(tmp_path / "x.bat")}, "must end in"), ({"text": "x", "save_to": "x.mp3"}, "full path"),
                      ({"text": "bad"}, "unknown voice"), ({}, "`text` is missing"), ({"text": 5}, "must be a string"), ({"text": "x", "speed": 2}, "not known"),
                      ({"text": "x", "format": "exe"}, "must be one of"), ({"text": "  "}, "no text")):
        text, bad = bot.call("create_audio", **args)
        assert bad and say in text


def test_recordings_are_transcribed(fv, bot, tmp_path):
    rec = tmp_path / "höre \"mich\".wav" if os.name != "nt" else tmp_path / "höre mich.wav"
    rec.write_bytes(b"RIFF" + bytes(3_000_000))
    assert bot.call("transcribe", path=str(rec)) == ("hello there", False)
    body = fv.seen[-1][2]
    assert body.count(bytes(3_000_000)) == 1 and b'filename="recording.wav"' in body and b'name="save"\r\n\r\nfalse' in body
    assert bot.call("transcribe", path=str(rec), speakers=True)[0] == "Speaker 1: hello\nSpeaker 2: there"
    text, _ = bot.call("transcribe", path=str(rec), save_to=str(tmp_path / "out.txt"))
    assert "out.txt" in text and (tmp_path / "out.txt").read_text(encoding="utf-8") == "hello there"
    assert bot.call("transcribe", path=str(tmp_path / "none.wav"))[1]


def test_a_request_taken_back_stops_the_render(fv, bot):
    bot.tell({"id": "a", "method": "tools/call", "params": {"name": "create_audio", "arguments": {"text": "wait"}, "_meta": NEW}})
    assert fv.waiting.wait(10)
    bot.tell({"method": "notifications/cancelled", "params": {"requestId": "a"}})
    assert bot.call("list_styles") == ("calm", False)     # the next answer is this one: nothing was said about "a"
    for _ in range(100):
        if fv.gone:
            break
        threading.Event().wait(0.05)
    assert fv.gone == [b""]


def test_when_firevoice_is_closed_or_elsewhere(fv, bot, tmp_path):
    f = connect.folder() / "connection.json"
    good = json.loads(f.read_text(encoding="utf-8"))
    f.write_text(json.dumps({**good, "url": "http://127.0.0.1:9"}), encoding="utf-8")
    text, bad = bot.call("list_voices")
    assert bad and "open the FireVoice app" in text
    f.write_text(json.dumps({**good, "url": "http://example.com"}), encoding="utf-8")      # what is said goes nowhere else
    assert "does not point to this computer" in bot.call("list_voices")[0]
    f.unlink()
    assert "not running" in bot.call("list_voices")[0]


def test_no_key_is_needed_unless_the_server_was_given_one(fv, bot):
    c = connect.command()
    assert c["ready"] and Path(c["args"][-1]).exists()
    assert not bot.call("create_audio", text="hi")[1] and fv.seen[-1][1].get("Authorization") is None
    fv.key = "sesame"
    connect.publish(fv.server_address[1], True)
    assert not connect.command()["ready"]
    text, bad = bot.call("create_audio", text="hi")
    assert bad and "FIREVOICE_API_KEY" in text
    a = Assistant({**os.environ, "FIREVOICE_API_KEY": "sesame", "USERPROFILE": str(connect.folder()), "HOME": str(connect.folder())})
    assert not a.call("create_audio", text="hi")[1]
    a.p.stdin.close()
    assert a.p.wait(timeout=10) == 0
