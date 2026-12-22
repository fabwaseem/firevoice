"""Read a document (EPUB, PDF, Word, HTML, Markdown, plain text) as a script for a project.

`read_document(data, name)` returns {"title", "author", "format", "text", "chapters", "words", "notes"}. The text is what
projects.parse_text expects: a "# Title" line starts a chapter, a blank line ends a paragraph. Nothing is fetched and
nothing in the file is run; EPUB and Word files are read with the standard library, PDFs with pypdf.
"""
from __future__ import annotations

import io
import posixpath
import re
import threading
import zipfile
from collections import Counter
from html.parser import HTMLParser
from pathlib import PurePath
from typing import Callable, Optional
from urllib.parse import unquote
from xml.etree import ElementTree as ET

from .service import FireVoiceError
from .types import Cancelled

MAX_FILE = 200 * 1024 * 1024       # the document itself
MAX_MEMBER = 60 * 1024 * 1024      # one unpacked file inside an EPUB or Word document
MAX_TEXT = 5_000_000               # what a project takes (ProjectNew.text)
FORMATS = (".epub", ".pdf", ".docx", ".txt", ".md", ".markdown", ".html", ".htm", ".xhtml")
UNSUPPORTED = {
    ".doc": "This is an old Word file (.doc). Open it in Word or LibreOffice, save it as .docx, and open that.",
    ".mobi": "Kindle files cannot be read. Convert the book to EPUB first (Calibre does this for free).",
    ".azw": "Kindle files cannot be read. Convert the book to EPUB first (Calibre does this for free).",
    ".azw3": "Kindle files cannot be read. Convert the book to EPUB first (Calibre does this for free).",
    ".rtf": "Rich text files (.rtf) cannot be read. Save it as .docx or .txt, and open that.",
    ".odt": "OpenDocument files (.odt) cannot be read. Save it as .docx, and open that.",
    ".pages": "Pages files cannot be read. In Pages, export it to Word or EPUB, and open that.",
}


def _bad(msg: str) -> FireVoiceError:
    return FireVoiceError("bad_request", msg)


def _clean(s: str) -> str:
    """One line of readable text: soft hyphens and zero-width characters out, all white space to single spaces."""
    return re.sub(r"\s+", " ", re.sub("[\u00ad\u200b\u200c\u2060\ufeff]", "", s)).strip() if s else ""


class _Script:
    """Collects headings and paragraphs. Headings that follow each other are one ("Chapter 1", "The Storm")."""

    def __init__(self) -> None:
        self.items: list[tuple[str, str]] = []

    def heading(self, s: str) -> None:
        s = _clean(s).lstrip("# ")[:110]
        if not s:
            return
        if self.items and self.items[-1][0] == "h":
            last = self.items[-1][1]
            if s.lower() in last.lower():
                return
            if len(last) + len(s) < 108:
                self.items[-1] = ("h", f"{last}: {s}" if last[-1:].isalnum() else f"{last} {s}")
                return
        self.items.append(("h", s))

    def para(self, s: str) -> None:
        s = _clean(s).lstrip("#").strip()
        if re.search(r"\w", s):        # rows of stars and rules are not read aloud
            self.items.append(("p", s))

    def text(self) -> str:
        return "\n\n".join(f"# {s}" if k == "h" else s for k, s in self.items)


# ------------------------------------------------------------------ zip and XML
class _Zip:
    def __init__(self, data: bytes, what: str) -> None:
        self.what = what
        try:
            self.z = zipfile.ZipFile(io.BytesIO(data))
        except zipfile.BadZipFile:
            raise _bad(f"This {what} file is damaged or is not really one.")
        self.names = {n.lower(): n for n in self.z.namelist()}

    def read(self, name: str) -> Optional[bytes]:
        real = self.names.get(name.lower())
        if real is None:
            return None
        if self.z.getinfo(real).file_size > MAX_MEMBER:
            raise _bad(f"A part of this {self.what} file is too large to read.")
        try:
            with self.z.open(real) as f:
                data = f.read(MAX_MEMBER + 1)      # never trust the size the file claims
        except (zipfile.BadZipFile, RuntimeError, NotImplementedError, OSError, EOFError):
            raise _bad(f"This {self.what} file is damaged or protected, so it cannot be read.")
        if len(data) > MAX_MEMBER:
            raise _bad(f"A part of this {self.what} file is too large to read.")
        return data

    def xml(self, name: str) -> Optional[ET.Element]:
        data = self.read(name)
        if data is None:
            return None
        if b"<!ENTITY" in data:                    # entity tricks can blow a small file up to gigabytes
            raise _bad(f"This {self.what} file has contents FireVoice does not read.")
        try:
            return ET.fromstring(data)
        except ET.ParseError:
            raise _bad(f"This {self.what} file is damaged or is not really one.")


def _local(e: ET.Element) -> str:
    return e.tag.rsplit("}", 1)[-1] if isinstance(e.tag, str) else ""


def _find(root: Optional[ET.Element], name: str) -> list[ET.Element]:
    return [e for e in root.iter() if _local(e) == name] if root is not None else []


# ------------------------------------------------------------------ HTML (EPUB chapters)
_BLOCK = {"p", "div", "li", "blockquote", "section", "article", "td", "th", "tr", "dt", "dd", "figcaption", "pre", "body", "table",
          "ul", "ol", "dl", "header", "footer", "aside", "main", "hr", "figure", "h1", "h2", "h3", "h4", "h5", "h6"}
_SKIP = {"script", "style", "head", "nav", "svg", "math", "template", "rt", "rp"}
_VOID = {"br", "hr", "img", "input", "meta", "link", "col", "wbr", "area", "base", "embed", "source", "track"}


class _Html(HTMLParser):
    """Block elements become paragraphs, h1 and h2 chapters. Note markers ("12" in superscript links) are left out."""

    def __init__(self, out: _Script) -> None:
        super().__init__(convert_charrefs=True)
        self.out, self.buf, self.skip, self.head, self.headings = out, [], [], None, 0

    def _flush(self) -> None:
        s, self.buf = "".join(self.buf), []
        if self.head in ("h1", "h2"):
            if _clean(s):
                self.headings += 1
            self.out.heading(s)
        else:
            self.out.para(s)

    def handle_starttag(self, tag, attrs):
        if self.skip:
            if tag not in _VOID:
                self.skip.append(tag)
            return
        a = {k: v or "" for k, v in attrs}
        note = "noteref" in (a.get("epub:type", "") + a.get("role", ""))
        if (tag in _SKIP or note or "hidden" in a) and tag not in _VOID:
            self.skip.append(tag)
        elif tag == "br":
            self.buf.append(" ")
        elif tag in _BLOCK:
            self._flush()
            if re.fullmatch(r"h[1-6]", tag):
                self.head = tag

    def handle_startendtag(self, tag, attrs):
        if not self.skip and tag in _BLOCK | {"br"}:
            self._flush() if tag != "br" else self.buf.append(" ")

    def handle_endtag(self, tag):
        if self.skip:
            # tolerate unclosed tags inside: close up to the matching one
            if tag in self.skip:
                while self.skip.pop() != tag:
                    pass
            return
        if tag in _BLOCK:
            self._flush()
            if tag == self.head:
                self.head = None

    def handle_data(self, data):
        if not self.skip:
            self.buf.append(data)

    def close(self):
        super().close()
        self._flush()


def _decode(data: bytes) -> str:
    if data[:2] in (b"\xff\xfe", b"\xfe\xff"):
        return data.decode("utf-16", "replace")
    try:
        return data.decode("utf-8-sig")
    except UnicodeDecodeError:
        m = re.search(rb"""(?:charset|encoding)\s*=\s*["']?([\w-]+)""", data[:2000])
        try:
            return data.decode(m.group(1).decode("ascii") if m else "cp1252", "replace")
        except LookupError:
            return data.decode("cp1252", "replace")


def _html(text: str, out: _Script) -> int:
    p = _Html(out)
    p.feed(text)
    p.close()
    return p.headings


def _epub(data: bytes, check: Callable[[], None]) -> dict:
    z = _Zip(data, "EPUB")
    if z.read("META-INF/encryption.xml") and z.read("META-INF/rights.xml"):
        raise _bad("This book is copy-protected (DRM), so FireVoice cannot read it.")
    root = next((e.get("full-path") for e in _find(z.xml("META-INF/container.xml"), "rootfile") if e.get("full-path")), None)
    opf = z.xml(root) if root else None
    if opf is None:
        raise _bad("This EPUB file is damaged or is not really one.")
    base = posixpath.dirname(root)

    def at(href: str, folder: str = base) -> str:
        return posixpath.normpath(posixpath.join(folder, unquote(href.split("#")[0])))
    items = {e.get("id"): e for e in _find(opf, "item")}
    # chapter names from the table of contents, for files that start without a heading
    names: dict[str, str] = {}
    for it in items.values():
        path = at(it.get("href") or "")
        if it.get("media-type") == "application/x-dtbncx+xml":
            for np in _find(z.xml(path), "navPoint"):
                src = next((c.get("src") for c in np if _local(c) == "content"), None)
                lab = next(("".join(c.itertext()) for c in np if _local(c) == "navLabel"), "")
                if src:
                    names.setdefault(at(src, posixpath.dirname(path)), _clean(lab))
        elif "nav" in (it.get("properties") or "").split():
            for m in re.finditer(r"""<a\b[^>]*\bhref\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>""", _decode(z.read(path) or b""), re.S | re.I):
                names.setdefault(at(m.group(1), posixpath.dirname(path)), _clean(re.sub(r"<[^>]+>", "", m.group(2))))
    out = _Script()
    for ref in _find(opf, "itemref"):
        check()
        it = items.get(ref.get("idref"))
        if it is None or ref.get("linear") == "no" or "nav" in (it.get("properties") or "").split():
            continue
        path = at(it.get("href") or "")
        raw = z.read(path)
        if not raw or not re.search(r"html|xml", it.get("media-type") or "html"):
            continue
        part = _Script()
        if not _html(_decode(raw), part) and names.get(path) and part.items:
            out.heading(names[path])
        for kind, s in part.items:
            (out.heading if kind == "h" else out.para)(s)
    meta = {k: next((_clean("".join(e.itertext())) for e in _find(opf, k)), "") for k in ("title", "creator")}
    return {"title": meta["title"], "author": meta["creator"], "text": out.text(), "notes": []}


# ------------------------------------------------------------------ Word
_W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def _docx(data: bytes, check: Callable[[], None]) -> dict:
    z = _Zip(data, "Word")
    doc = z.xml("word/document.xml")
    if doc is None:
        raise _bad("This Word file is damaged or is not really one.")
    # a style's built-in name is English in every language of Word; its id is not
    styles = {}
    for s in _find(z.xml("word/styles.xml"), "style"):
        n = s.find(f"{_W}name")
        styles[s.get(f"{_W}styleId")] = (n.get(f"{_W}val") if n is not None else "").lower()

    def words(e: ET.Element) -> str:
        t = _local(e)
        if t in ("del", "txbxContent", "Fallback", "pPr", "rPr"):    # deleted text, text boxes (listed twice)
            return ""
        if t == "t":
            return e.text or ""
        if t in ("tab", "br", "cr"):
            return " "
        if t == "noBreakHyphen":
            return "-"
        return "".join(words(c) for c in e)
    out, title = _Script(), ""
    for i, p in enumerate(doc.iter(f"{_W}p")):
        if i % 500 == 0:
            check()
        st = p.find(f"{_W}pPr/{_W}pStyle")
        style = styles.get(st.get(f"{_W}val"), "") if st is not None else ""
        s = words(p)
        if style == "title" and not title:
            title = _clean(s)
        elif style in ("heading 1", "heading 2"):
            out.heading(s)
        elif not style.startswith("toc "):
            out.para(s)
    core = z.xml("docProps/core.xml")
    meta = {k: next((_clean(e.text or "") for e in _find(core, k)), "") for k in ("title", "creator")}
    return {"title": title or meta["title"], "author": meta["creator"], "text": out.text(), "notes": []}


# ------------------------------------------------------------------ PDF
_END = re.compile(r"""[.!?:;…。！？۔؟]["'”’)\]]*$""")


def _pdf_paragraphs(pages: list[list[str]], marks: dict[int, list[str]]) -> _Script:
    """Paragraphs from the lines of each page. A PDF only knows where each line sits, so: running heads, page numbers
    and hyphens at line ends go, and a line that ends a sentence well short of the usual width ends its paragraph."""
    edge = Counter()
    norm = lambda s: re.sub(r"\d+", "#", s.lower())                    # noqa: E731
    for ls in pages:
        edge.update({norm(x) for x in ls[:2] + ls[-2:]})
    often = {s for s, n in edge.items() if n >= 3 and n >= 0.3 * len(pages)}
    # left and right pages often have their own running head, so 30% of the pages is enough
    number = re.compile(r"^[\W_]*(?:page\s*)?(?:\d{1,4}|[ivxlc]{1,7})(?:\s*(?:of|/)\s*\d+)?[\W_]*$", re.I)
    body = []
    for ls in pages:
        ls = list(ls)
        for end in (0, -1):
            while ls and (norm(ls[end]) in often or number.match(ls[end])):
                ls.pop(end)
        body.append(ls)
    widths = sorted(len(x) for ls in body for x in ls if len(x) > 20)
    usual = widths[int(len(widths) * 0.7)] if widths else 60
    out, buf = _Script(), ""

    def flush():
        nonlocal buf
        out.para(buf)
        buf = ""
    for i, ls in enumerate(body):
        for name in marks.get(i, []):
            flush()
            out.heading(name)
            # the page repeats the title in large type: do not read it twice
            key = re.sub(r"\W+", "", name).lower()
            seen = ""
            for k, x in enumerate(ls[:4]):
                seen += re.sub(r"\W+", "", x).lower()
                if key and seen and (seen == key or key.endswith(seen)):
                    ls = ls[k + 1:]
                    break
        for x in ls:
            if not x:
                if _END.search(buf):
                    flush()
                continue
            if re.search(r"[^\W\d_]-$", buf) and x[:1].islower():
                buf = buf[:-1] + x
            else:
                buf = f"{buf} {x}" if buf else x
            if _END.search(x) and len(x) < 0.8 * usual:
                flush()
    flush()
    return out


def _pdf(data: bytes, check: Callable[[], None]) -> dict:
    try:
        from pypdf import PdfReader
    except ImportError:
        raise FireVoiceError("unavailable", "Reading PDFs needs a part that is not installed yet. Update FireVoice, then try again.")
    import logging
    logging.getLogger("pypdf").setLevel(logging.ERROR)       # it warns about every untidy file
    try:
        r = PdfReader(io.BytesIO(data))
        locked = r.is_encrypted and not r.decrypt("")
        n = 0 if locked else len(r.pages)
    except Exception as e:
        if "crypt" in f"{type(e).__name__} {e}".lower():      # an encryption only the optional library reads
            locked, n = True, 0
        else:
            raise _bad("This PDF is damaged or is not really one.")
    if locked:
        raise _bad("This PDF is protected with a password. Save a copy without the password, and open that.")
    pages, failed = [], 0
    for i in range(n):
        check()
        try:
            t = r.pages[i].extract_text() or ""
        except Exception:
            t, failed = "", failed + 1
        pages.append([_clean(x) for x in t.split("\n")])
    for ls in pages:                                          # blank lines at the ends say nothing
        while ls and not ls[0]:
            ls.pop(0)
        while ls and not ls[-1]:
            ls.pop()
    if sum(len(x) for ls in pages for x in ls) < 20 * max(1, min(n, 5)):
        raise _bad("This PDF has no text in it: its pages are pictures (a scan). Run it through a text recognition (OCR) tool first.")
    marks: dict[int, list[str]] = {}
    try:
        top = [d for d in r.outline if not isinstance(d, list)]
        if len(top) == 1:                                     # some books put everything under one entry
            top = next((d for d in r.outline if isinstance(d, list)), top)
            top = [d for d in top if not isinstance(d, list)]
        for d in top if len(top) > 1 else []:
            k, name = r.get_destination_page_number(d), _clean(str(d.title))
            if k is not None and k >= 0 and name:
                marks.setdefault(k, []).append(name)
    except Exception:
        marks = {}                                            # a broken outline: one chapter, which can be split by hand
    empty = sum(1 for ls in pages if not ls)
    notes = ["PDFs do not say where paragraphs end, so check the text before you render it."]
    if failed or empty > max(2, 0.2 * n):
        notes.append(f"{empty} of {n} pages had no text (pictures or blank pages) and were left out.")
    m = r.metadata
    return {"title": _clean(str((m and m.title) or "")), "author": _clean(str((m and m.author) or "")),
            "text": _pdf_paragraphs(pages, marks).text(), "notes": notes}


def _markdown(s: str) -> str:
    """Markdown as it is read: headings stay, marks for emphasis, links, pictures, code and tables go."""
    s = re.sub(r"\A---\n.*?\n---\n", "", s, flags=re.S)                    # front matter
    s = re.sub(r"^(```|~~~).*?^\1[^\n]*$", "", s, flags=re.S | re.M)
    s = re.sub(r"<!--.*?-->", "", s, flags=re.S)
    s = re.sub(r"!\[[^\]]*\]\([^)]*\)", "", s)
    s = re.sub(r"\[([^\]]+)\](?:\([^)]*\)|\[[^\]]*\])", r"\1", s)
    s = re.sub(r"^#{4,6}\s+(.+?)\s*#*$", r"\1", s, flags=re.M)
    s = re.sub(r"^\s*(?:[-*_]\s*){3,}$", "", s, flags=re.M)
    s = re.sub(r"^\s*>\s?", "", s, flags=re.M)
    s = re.sub(r"^\s*(?:[-*+]|\d+[.)])\s+(.+)$", r"\n\1\n", s, flags=re.M)     # each list item is its own paragraph
    s = re.sub(r"(\*{1,3}|(?<!\w)_{1,3})(?=\S)(.+?)(?<=\S)\1(?!\w)", r"\2", s)
    return re.sub(r"\n{3,}", "\n\n", s.replace("`", "")).strip()


# ------------------------------------------------------------------ the entry point
def read_document(data: bytes, name: str, cancel: Optional[threading.Event] = None) -> dict:
    """The document as a script (see the top of this file). Raises FireVoiceError with a sentence for the user."""
    from .projects import parse_text
    stem, ext = PurePath(name or "document").stem, PurePath(name or "").suffix.lower()
    if ext in UNSUPPORTED:
        raise _bad(UNSUPPORTED[ext])
    if data[:5] == b"%PDF-":                                  # a wrong or missing file ending is common
        ext = ".pdf"
    if ext not in FORMATS:
        raise _bad("FireVoice reads EPUB, PDF, Word (.docx), HTML, Markdown and text files.")
    if not data:
        raise _bad("This file is empty.")
    if len(data) > MAX_FILE:
        raise _bad(f"This file is larger than {MAX_FILE // 1024 // 1024} MB.")

    def check() -> None:
        if cancel is not None and cancel.is_set():
            raise Cancelled("cancelled")
    if ext == ".epub":
        d = _epub(data, check)
    elif ext == ".pdf":
        d = _pdf(data, check)
    elif ext == ".docx":
        d = _docx(data, check)
    elif ext in (".html", ".htm", ".xhtml"):
        out, src = _Script(), _decode(data)
        _html(src, out)
        t = re.search(r"<title[^>]*>(.*?)</title>", src, re.S | re.I)
        import html
        d = {"title": _clean(html.unescape(t.group(1))) if t else "", "author": "", "text": out.text(), "notes": []}
    else:
        d = {"title": "", "author": "", "text": _decode(data).replace("\r\n", "\n").replace("\r", "\n").replace("\0", "").strip(), "notes": []}
        if ext != ".txt":
            d["text"] = _markdown(d["text"])
    if not re.search(r"\w", d["text"]):
        raise _bad("There is no text to read in this file.")
    if len(d["text"]) > MAX_TEXT:
        raise _bad("This document is too long for one project (over 5 million characters). Split it into parts first.")
    title = d["title"]
    if not title or re.search(r"^(untitled|unknown|microsoft word\b)|\.(docx?|indd|pdf|qxd)$", title, re.I):
        title = _clean(re.sub(r"[_]+", " ", stem)) or "Untitled project"
    return {**d, "title": title[:200], "format": ext.lstrip("."), "chapters": len(parse_text(d["text"])), "words": len(re.findall(r"\w+(?:['’]\w+)*", d["text"]))}
