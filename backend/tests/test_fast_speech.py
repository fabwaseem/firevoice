"""Faster English dictation: decoding, word times, your words, who writes which language, and the checked download."""
import hashlib
import threading

import numpy as np
import pytest

from firevoice import fast_speech as F
from firevoice import installer
from firevoice.dictation import LiveTranscriber

VOCAB = ["\u2581he", "llo", "\u2581there", ".", "<unk>", "<blk>"]


class _Session:
    def __init__(self, fn):
        self.run = lambda _names, feed: fn(feed)


def _model(steps):
    """A Parakeet whose decoder answers from a script: frame -> list of (token, frames to move on)."""
    m = F.Parakeet.__new__(F.Parakeet)
    m._lock, m._vocab, seen = threading.Lock(), VOCAB, {}
    m._mel = _Session(lambda f: (np.zeros((1, 128, 1), np.float32), np.array([1])))
    m._enc = _Session(lambda f: (np.arange(20, dtype=np.float32).reshape(1, 1, 20), np.array([20])))

    def dec(f):
        t = int(f["encoder_outputs"][0, 0, 0])
        n = seen[t] = seen.get(t, 0) + 1
        tok, step = (steps.get(t) or [(5, 1)])[min(n, len(steps.get(t) or [1])) - 1]
        y = np.zeros(6 + 5, np.float32)
        y[tok], y[6 + step] = 1, 1
        return y.reshape(1, 1, 1, -1), None, f["input_states_1"], f["input_states_2"]
    m._dec = _Session(dec)
    return m


def test_pieces_become_timed_words():
    w = _model({2: [(0, 0), (1, 2)], 6: [(2, 1)], 12: [(3, 1)]}).words(np.zeros(32000, np.float32))
    assert [x[0] for x in w] == ["hello", "there."]
    assert w[0][1:] == pytest.approx((0.16, 0.24)) and w[1][1:] == pytest.approx((0.48, 0.56))   # the full stop adds no time


def test_a_model_that_never_moves_on_still_ends():
    assert len(_model({3: [(0, 0)]}).words(np.zeros(32000, np.float32))) == 10


def test_long_sound_is_cut_where_it_is_quiet():
    a = np.ones(70 * F.SR, np.float32)
    a[26 * F.SR:26 * F.SR + 1600] = 0
    end = F._cut(a, 0)
    assert 26 * F.SR <= end <= 26 * F.SR + 1600
    assert F._cut(a, 60 * F.SR) == len(a)


@pytest.mark.parametrize("heard,want", [
    ("open fire voice, now", "open FireVoice, now"), ("Firevoyce's logo", "FireVoice's logo"), ("(waseem) wrote", "(Waseem) wrote"),
    ("ask Kubernetis today", "ask Kubernetes today"), ("the fire was hot", "the fire was hot"), ("a wise man", "a wise man"),
    ("new york times", "New York Times"), ("Marie came", "Marie came"),
])
def test_your_words_are_spelled_your_way(heard, want):
    ws = [(w, i, i + 1) for i, w in enumerate(heard.split())]
    out = F.spell(ws, "FireVoice, Waseem, Kubernetes, New York Times, Maria")
    assert " ".join(w for w, _, _ in out) == want
    assert out[0][1] == 0 and out[-1][2] == len(ws)          # times still cover what was said


class _Whisper:
    model_name = "small"

    def transcribe_window(self, audio, language=None, **k):
        return [("whisper", 0, 1)], language or "ur"

    def detect_language(self, audio):
        return [("ur", 1.0)]


class _Fast:
    model_name, fail = "parakeet", False

    def transcribe_window(self, audio, **k):
        if self.fail:
            raise RuntimeError("broken")
        return [("fast", 0, 1)], "en"


def test_only_english_goes_to_the_fast_model():
    m, a = F.WithWhisper(_Fast(), _Whisper()), np.zeros(10)
    who = lambda **k: m.transcribe_window(a, **k)[0][0][0]  # noqa: E731
    assert who(language="en") == "fast" and who(language="ur") == "whisper" and who() == "whisper"
    assert m.detect_language(a) == [("ur", 1.0)] and not hasattr(m, "speech_to_english")
    m.fast.fail = True
    assert who(language="en") == "whisper"                    # a failure never costs the dictation


def test_service_uses_it_when_installed_and_there_is_memory(svc, monkeypatch):
    from firevoice import hardware
    en, ml = _Whisper(), _Whisper()
    en.model_name = "base.en"
    svc._aligner, svc._ml_aligner = en, ml
    assert svc.dictation_aligner("en", None) is en
    monkeypatch.setattr(F, "installed", lambda: True)
    monkeypatch.setattr(F, "Parakeet", _Fast)
    monkeypatch.setattr(hardware, "_ram_gb", lambda: 8.0)
    assert isinstance(svc.dictation_aligner("en", None), F.WithWhisper)
    assert svc.dictation_aligner(None, None) is ml            # two large models do not fit next to the voices in 8 GB
    monkeypatch.setattr(hardware, "_ram_gb", lambda: 16.0)
    assert svc.dictation_aligner(None, None).whisper is ml
    en.model_name = "large-v3-turbo"                          # an NVIDIA card: nothing changes
    assert svc.dictation_aligner("en", None) is en


def test_suits(monkeypatch):
    monkeypatch.setattr(F, "installed", lambda: False)       # not what this computer happens to have
    assert not F.suits({"accelerator": "cuda", "ram_gb": 32})[0]
    assert not F.suits({"accelerator": "none", "ram_gb": 6})[0]
    assert F.suits({"accelerator": "none", "ram_gb": 7.8, "disk_free_gb": 50}) == (True, "")
    assert "disk" in F.suits({"accelerator": "none", "ram_gb": 16, "disk_free_gb": 0.2})[1]


def test_download_is_checked_and_can_be_removed(svc, tmp_path, monkeypatch):
    src = tmp_path / "src"
    src.mkdir()
    (src / "a.bin").write_bytes(b"a" * 1000)
    (src / "b.bin").write_bytes(b"b" * 500)
    good = {n: (s, hashlib.sha256(c * s).hexdigest()) for n, s, c in (("a.bin", 1000, b"a"), ("b.bin", 500, b"b"))}
    monkeypatch.setattr(F, "_URL", src.as_uri())
    monkeypatch.setattr(F, "FILES", good)
    seen = []
    F.install(lambda d, t, m: seen.append((d, t)), threading.Event())
    assert F.installed() and seen[-1] == (1500, 1500) and [d for d, _ in seen] == sorted(d for d, _ in seen)
    assert svc.fast_speech_remove()["installed"] is False and not F.folder().exists()
    monkeypatch.setattr(F, "FILES", {**good, "b.bin": (500, "0" * 64)})
    with pytest.raises(installer.InstallError):
        F.install(lambda *a: None, threading.Event())
    assert not F.installed()


def test_the_detector_is_asked_once_per_sound():
    calls = []
    live = LiveTranscriber(lambda a, **k: ([("hi", 0.0, 0.5)], "en"), languages=["en", "ur"], refine=True, scored=lambda a, **k: ([], "en", 0.0),
                           detect=lambda a: calls.append(len(a)) or [("en", 0.97), ("ur", 0.03)])
    live.feed(np.full(32000, 0.1, np.float32))
    assert live.finish()["text"] == "Hi" or live.language == "en"
    assert calls == [32000]
