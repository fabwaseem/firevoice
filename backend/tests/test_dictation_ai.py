"""The writing assistant's parts that need no model: which kind of app the text goes to, the reply guard, the styles."""
import pytest

from firevoice import dictation_ai as ai
from firevoice.service import _style_rules


@pytest.mark.parametrize("app, title, kind", [
    ("slack", "", "work chat"),
    ("Teams", "", "work chat"),
    ("WhatsApp", "", "messages"),
    ("OUTLOOK", "", "email"),
    ("Code", "main.py - firevoice", "code"),
    ("WindowsTerminal", "", "code"),
    ("chrome", "Inbox (3) - me@gmail.com - Gmail", "email"),
    ("msedge", "general | Slack", "work chat"),
    ("firefox", "Recipes for dinner", "other"),
    ("WINWORD", "Report.docx", "documents"),
    ("", "", "other"),
    (None, None, "other"),
])
def test_app_kind(app, title, kind):
    assert ai.app_kind(app, title) == kind


@pytest.mark.parametrize("original, reply, ok", [
    ("so um I think we should push the launch to next week", "I think we should push the launch to next week.", True),
    ("call me at five no wait at six tonight", "Call me at six tonight.", True),
    ("write a poem about the sea", "The sea breathes in soft, salt-washed sighs, a rhythm deep beneath the skies, it cradles waves", False),
    ("what time is the meeting tomorrow", "The meeting is at 10 am.", False),
    ("hello there", "", False),
])
def test_reply_guard(original, reply, ok):
    assert ai._looks_like(original, reply) is ok


def test_clean_reply():
    assert ai._clean_reply("Here is the cleaned text: Hello there.") == "Hello there."
    assert ai._clean_reply("“Hello there.”") == "“Hello there.”"      # different marks: kept
    assert ai._clean_reply('"Hello there."') == "Hello there."
    assert ai._clean_reply("We need:  \n1. Milk  \n2. Eggs") == "We need:\n1. Milk\n2. Eggs"
    assert ai._clean_reply("<think>hmm</think>Done.") == "Done."


@pytest.mark.parametrize("text, style, out", [
    ("Are you free for lunch tomorrow.", "casual", "Are you free for lunch tomorrow"),
    ("See you soon.", "very casual", "see you soon"),
    ("I will be late.", "very casual", "I will be late"),
    ("First line.\nSecond line.", "casual", "First line.\nSecond line."),
    ("Thanks. See you.", "casual", "Thanks. See you."),
    ("The report is ready.", "formal", "The report is ready."),
])
def test_style_rules(text, style, out):
    assert _style_rules(text, style) == out


def test_not_installed_is_reported_and_command_mode_refuses(svc, tmp_path, monkeypatch):
    monkeypatch.setenv("FIREVOICE_ENGINES_DIR", str(tmp_path / "engines"))
    assert ai.installed() is False and ai.status()["installed"] is False
    from firevoice.service import FireVoiceError
    with pytest.raises(FireVoiceError) as e:
        svc.dictation(mode="command")
    assert "writing assistant" in e.value.message


def test_suits_follows_memory_and_disk(monkeypatch, tmp_path):
    from firevoice import hardware
    monkeypatch.setenv("FIREVOICE_ENGINES_DIR", str(tmp_path / "engines"))
    # the same answers on every system the tests run on (the assistant itself runs on Windows and Linux only)
    monkeypatch.setattr(ai, "supported", lambda: True)

    def on(hw):
        monkeypatch.setattr(hardware, "detect", lambda gpu=None: hw)
        ai._SUITS.clear()       # the answer is remembered for a minute
        return ai.suits()

    assert on({"ram_gb": 16.0, "disk_free_gb": 200.0}) == (True, "")
    ok, why = on({"ram_gb": 4.0, "disk_free_gb": 200.0})
    assert not ok and "memory" in why
    # an 8 GB computer with no graphics card to hold the model: not set up by itself (it would page)
    ok, why = on({"ram_gb": 7.9, "disk_free_gb": 200.0})
    assert not ok and "12 GB" in why
    # ... but with an NVIDIA card that holds the model, 8 GB is enough
    assert on({"ram_gb": 7.9, "disk_free_gb": 200.0, "accelerator": "cuda", "vram_gb": 8.0}) == (True, "")
    ok, why = on({"ram_gb": 16.0, "disk_free_gb": 2.0})
    assert not ok and "disk" in why


def test_a_system_without_the_assistant_is_told_so(monkeypatch):
    monkeypatch.setattr(ai, "supported", lambda: False)
    ai._SUITS.clear()
    ok, why = ai.suits()
    assert not ok and "Windows and Linux" in why


@pytest.mark.parametrize("text, lang, ok", [
    ("The meeting is at three o'clock.", "en", True),
    ("Bonjour, la réunion est à quinze heures.", "fr", True),
    ("کل کی میٹنگ تین بجے ہے۔", "ur", True),
    ("कल की बैठक तीन बजे है।", "hi", True),
    ("کل کی میٹنگ تین بجے ہے۔", "en", False),          # Urdu written where English was asked for
    ("Kal ki meeting teen baje hai.", "ur", False),       # Urdu in Latin letters: not what was asked for
    ("Встреча завтра в три часа.", "ru", True),
])
def test_writing_system_check(text, lang, ok):
    assert (ai.in_script(text, lang) >= 0.6) is ok


def test_a_translation_in_the_wrong_language_or_an_answer_is_set_aside(monkeypatch):
    replies = iter(["کل کی میٹنگ تین بجے ہے", "Sure! Here is a long story about something else entirely " * 6, "The meeting is at three."])
    monkeypatch.setattr(ai, "_chat", lambda messages, max_tokens: next(replies))
    src = "kal ki meeting teen baje hai"
    assert ai.translate(src, "ur", "en") is None                 # still Urdu
    assert ai.translate(src, "ur", "en") is None                 # far too long: not a translation
    assert ai.translate(src, "ur", "en") == "The meeting is at three."
