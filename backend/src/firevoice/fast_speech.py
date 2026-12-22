"""Faster English dictation without an NVIDIA card: NVIDIA's Parakeet TDT 0.6B v3 on the processor.

An optional download. Measured on 60 recordings of people (4 threads, 2026-12): 3 s of speech in 0.08 s instead of 0.35 s,
with 2 to 3 wrong words in 100 instead of 5 to 9 (Whisper base.en). It writes nonsense for languages it does not know
(Urdu), so it is only ever given English: Whisper still hears which language is spoken, and writes all the others.

The model is NVIDIA's (CC BY 4.0), in the ONNX form made by istupakov; it runs on onnxruntime, which the speech packages
already bring. The files are pinned to one revision and checked by size and SHA-256.
"""
from __future__ import annotations

import logging
import re
import shutil
import threading
import time
from difflib import SequenceMatcher
from pathlib import Path
from typing import Callable, Optional

import numpy as np

log = logging.getLogger("firevoice")

NAME = "Parakeet TDT 0.6B v3"
_URL = "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/2b137ccbd5ba5421c1e1391a227af0ab94a9beb5"
FILES = {
    "encoder-model.int8.onnx": (636_386_400, "e8d4ad9e39f32d3fa75d7b688bd125fb9e4e471f84ef633254d8407982c80642"),
    "decoder_joint-model.int8.onnx": (23_543_873, "d72f8bc415771d70a03ce0bc5cb4d585ea1affb38d6c8177b44552915e5863b6"),
    "nemo128.onnx": (138_778, "52a876971ab68a567d3654ae5790234601146ca2808381204e00fdc5b99a3c07"),
    "vocab.txt": (93_939, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
}
MIN_RAM_GB = 7.5         # next to the small English Whisper ("8 GB" computers report 7.6 to 8.5)
MIN_RAM_GB_MIXED = 11.5  # next to the multilingual Whisper, for a speaker of several languages
SR = 16000
FRAME = 0.08             # seconds of sound per step of the encoder
MAX_CHUNK = 30.0         # longer sound is cut at a quiet moment: the encoder's memory grows with the length


# ------------------------------------------------------------------------------------------------ the files
def folder() -> Path:
    from . import paths
    return paths.engines_dir() / "fast-speech"


def installed() -> bool:
    d = folder()
    return (d / ".ok").exists() and all((d / n).exists() and (d / n).stat().st_size == size for n, (size, _) in FILES.items())


def size_gb() -> float:
    return sum(s for s, _ in FILES.values()) / 1e9


def suits(hw: Optional[dict] = None) -> tuple[bool, str]:
    """Whether it helps on this computer: -> (yes, why not)."""
    if hw is None:
        try:
            from . import hardware
            hw = hardware.detect()
        except Exception:  # noqa: BLE001
            return True, ""
    if hw.get("accelerator") == "cuda":
        return False, "Dictation already runs on your NVIDIA card."
    ram, disk = hw.get("ram_gb"), hw.get("disk_free_gb")
    if ram is not None and ram < MIN_RAM_GB:
        return False, f"It needs about 8 GB of memory and this computer has {ram:.0f} GB."
    if disk is not None and disk < size_gb() + 0.5 and not installed():
        return False, f"It needs about {size_gb() + 0.5:.1f} GB of free disk space and {disk:.1f} GB is free."
    return True, ""


def status() -> dict:
    ok, why = suits()
    return {"name": NAME, "installed": installed(), "size_gb": round(size_gb(), 2), "suits": ok, "suits_reason": why}


def install(progress: Callable[[float, float, str], None], cancel: threading.Event) -> dict:
    """Download the model (resumable, checked) into <engines>/fast-speech/."""
    from . import installer
    from .rate import Speedometer
    from .voicepack import VoicePackCancelled, VoicePackError, _download
    d, t0 = folder(), time.time()
    total = sum(s for s, _ in FILES.values())
    if installed():
        progress(total, total, "already installed")
        return {"seconds": 0.0}
    d.mkdir(parents=True, exist_ok=True)
    (d / ".ok").unlink(missing_ok=True)
    have = {n for n, (s, _) in FILES.items() if (d / n).exists() and (d / n).stat().st_size == s}
    installer._check_disk(sum(s for n, (s, _) in FILES.items() if n not in have) / 1e9 + 0.3)
    meter, before = Speedometer("Downloading faster dictation"), 0
    try:
        for n, (size, sha) in FILES.items():
            if n not in have:
                first = [True]

                def report(done: float, _t: float, _m: str) -> None:
                    if first[0]:                 # what was saved earlier, or by the file before, is not speed
                        first[0] = False
                        meter.rebase(before + done)
                    progress(before + done, total, meter.text(before + done, total))
                _download(f"{_URL}/{n}", d / n, size, sha, report, cancel)
            before += size
    except VoicePackCancelled:
        raise installer.InstallCancelled("cancelled")
    except VoicePackError as e:
        raise installer.InstallError(str(e))
    (d / ".ok").write_text("1", encoding="utf-8")
    progress(total, total, "installed")
    return {"seconds": round(time.time() - t0, 1)}


def uninstall() -> None:
    shutil.rmtree(folder(), ignore_errors=True)


# ------------------------------------------------------------------------------------------------ your words
_EDGE = re.compile(r"^(\W*)(.*?)((?:['\u2019]s)?\W*)$", re.S)


def _letters(s: str) -> str:
    return re.sub(r"[\W_]+", "", s).lower()


def spell(words: list[tuple[str, float, float]], hotwords: Optional[str]) -> list[tuple[str, float, float]]:
    """Whisper is told which names to expect; this model cannot be. So a word (or two or three in a row) that is one of
    the speaker's words in all but a letter or two is written their way: "fire voice" and "FireVoyce" -> "FireVoice".
    Short words must match exactly: one letter is often another word there."""
    terms = [(t, _letters(t), len(t.split())) for t in (x.strip() for x in (hotwords or "").split(",")) if len(_letters(t)) >= 3]
    if not terms or not words:
        return words
    out, i = [], 0
    while i < len(words):
        best = None
        for t, key, n in terms:
            for k in range(1, min(n + 2, len(words) - i) + 1):
                got = _letters("".join(_EDGE.match(w[0]).group(2) for w in words[i:i + k]))
                if not got or abs(len(got) - len(key)) > 2:
                    continue
                if got == key:
                    r = 1.0
                elif k == n and len(key) >= 7 and got[0] == key[0]:
                    r = SequenceMatcher(None, got, key, autojunk=False).ratio()
                else:
                    continue
                if r >= 0.86 and (best is None or (r, k) > best[:2]):
                    best = (r, k, t)
        if best:
            _, k, t = best
            out.append((_EDGE.match(words[i][0]).group(1) + t + _EDGE.match(words[i + k - 1][0]).group(3), words[i][1], words[i + k - 1][2]))
            i += k
        else:
            out.append(words[i])
            i += 1
    return out


# ------------------------------------------------------------------------------------------------ the model
class Parakeet:
    model_name, device = "parakeet-tdt-0.6b-v3", "cpu"

    def __init__(self, where: Optional[Path] = None, threads: Optional[int] = None):
        import os

        import onnxruntime as ort
        from .asr import _cpu_threads
        d = where or folder()
        n = threads or _cpu_threads() or min(8, max(1, (os.cpu_count() or 4) // 2))

        def load(name: str, threads: int):
            o = ort.SessionOptions()
            o.intra_op_num_threads, o.inter_op_num_threads = threads, 1
            return ort.InferenceSession(str(d / name), o, providers=["CPUExecutionProvider"])
        self._mel, self._enc = load("nemo128.onnx", 1), load("encoder-model.int8.onnx", n)
        self._dec = load("decoder_joint-model.int8.onnx", 1)      # tiny steps, one after another: more threads slow it down
        self._vocab = [ln.rsplit(" ", 1)[0] for ln in (d / "vocab.txt").read_text(encoding="utf-8").splitlines() if ln]
        self._lock = threading.Lock()

    def words(self, audio: np.ndarray) -> list[tuple[str, float, float]]:
        """16 kHz mono speech -> (word, start, end) in seconds."""
        a, out, at = np.asarray(audio, dtype=np.float32).reshape(-1), [], 0
        while len(a) - at >= SR // 10:
            end = _cut(a, at)
            out += [(w, s + at / SR, e + at / SR) for w, s, e in self._chunk(a[at:end])]
            at = end
        return out

    def _chunk(self, a: np.ndarray) -> list[tuple[str, float, float]]:
        with self._lock:
            mel, n = self._mel.run(None, {"waveforms": a[None], "waveforms_lens": np.array([len(a)], np.int64)})
            enc, m = self._enc.run(None, {"audio_signal": mel, "length": n})
            return self._join(self._decode(enc, int(m[0])), len(a) / SR)

    def _decode(self, enc: np.ndarray, frames: int) -> list[tuple[str, float]]:
        """Greedy decoding: each step gives a piece of a word (or none) and how many frames to move on."""
        blank = len(self._vocab) - 1
        state = [np.zeros((2, 1, 640), np.float32), np.zeros((2, 1, 640), np.float32)]
        t, last, stuck, out = 0, blank, 0, []
        while t < frames:
            y, _, s1, s2 = self._dec.run(None, {
                "encoder_outputs": enc[:, :, t:t + 1], "targets": np.array([[last]], np.int32), "target_length": np.array([1], np.int32),
                "input_states_1": state[0], "input_states_2": state[1]})
            y = y.reshape(-1)
            tok, step = int(y[:blank + 1].argmax()), int(y[blank + 1:].argmax())
            if tok != blank:
                out.append((self._vocab[tok], t * FRAME))
                last, state = tok, [s1, s2]
            stuck = 0 if step else stuck + 1
            if not step and (tok == blank or stuck >= 10):       # never stay on one frame for good
                step, stuck = 1, 0
            t += step
        return out

    @staticmethod
    def _join(pieces: list[tuple[str, float]], total: float) -> list[tuple[str, float, float]]:
        words: list[list] = []
        for p, t in pieces:
            if p.startswith("<") and p.endswith(">"):
                continue
            if p.startswith("\u2581") or not words:
                words.append([p.replace("\u2581", ""), t, t + FRAME])
            else:
                words[-1][0] += p.replace("\u2581", "")
                if re.search(r"\w", p):                          # a full stop is written after the pause, not said in it
                    words[-1][2] = t + FRAME
        return [(w, s, min(max(e, s + 0.02), total)) for w, s, e in words if w]

    def transcribe_window(self, audio: np.ndarray, language: Optional[str] = None, prompt: Optional[str] = None,
                          hotwords: Optional[str] = None, beam: int = 1) -> tuple[list[tuple[str, float, float]], Optional[str]]:
        from .asr import spoken
        return spell(spoken(audio, self.words(audio)), hotwords), "en"


def _cut(a: np.ndarray, at: int) -> int:
    """Where the chunk that starts at `at` ends: all of it, or the quietest moment of its last eight seconds."""
    if len(a) - at <= int(MAX_CHUNK * SR):
        return len(a)
    hop, lo, hi = SR // 20, at + int((MAX_CHUNK - 8) * SR), at + int(MAX_CHUNK * SR)
    frames = a[lo:lo + (hi - lo) // hop * hop].reshape(-1, hop)
    return lo + int(np.square(frames).mean(axis=1).argmin()) * hop + hop // 2


class WithWhisper:
    """What a dictation listens with: English goes to Parakeet, everything else (which language it is, the other
    languages, comparing two of them, translation) to Whisper. Whisper also steps in should Parakeet fail."""

    device = "cpu"

    def __init__(self, fast: Parakeet, whisper):
        self.fast, self.whisper = fast, whisper
        self.english_only = str(getattr(whisper, "model_name", "")).endswith(".en")
        self.model_name = f"{fast.model_name} with {getattr(whisper, 'model_name', '?')}"

    def __getattr__(self, name: str):
        return getattr(self.__dict__["whisper"], name)

    def transcribe_window(self, audio, language=None, prompt=None, hotwords=None, beam=1):
        if language == "en" or (language is None and self.english_only):
            try:
                return self.fast.transcribe_window(audio, language="en", hotwords=hotwords)
            except Exception:  # noqa: BLE001
                log.exception("fast dictation failed; Whisper takes over")
        return self.whisper.transcribe_window(audio, language=language, prompt=prompt, hotwords=hotwords, beam=beam)
