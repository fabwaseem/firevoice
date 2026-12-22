"""Documents as project scripts: EPUB, Word, PDF, HTML, Markdown and text, and the files that must be refused kindly."""
import io
import threading
import zipfile

import pytest

from firevoice.documents import _pdf_paragraphs, read_document
from firevoice.projects import parse_text
from firevoice.service import FireVoiceError
from firevoice.types import Cancelled

W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'


def _zip(files: dict) -> bytes:
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        for n, s in files.items():
            z.writestr(n, s)
    return b.getvalue()


def _epub(**extra) -> bytes:
    return _zip({
        "mimetype": "application/epub+zip",
        "META-INF/container.xml": '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/book.opf"/></rootfiles></container>',
        "OEBPS/book.opf": '''<package xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>The Lighthouse</dc:title><dc:creator>A. Keeper</dc:creator></metadata>
          <manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="n" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
          <item id="b" href="text/two%20b.xhtml" media-type="application/xhtml+xml"/><item id="a" href="text/one.xhtml" media-type="application/xhtml+xml"/></manifest>
          <spine><itemref idref="n"/><itemref idref="a"/><itemref idref="b"/></spine></package>''',
        "OEBPS/toc.ncx": '<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap><navPoint><navLabel><text>The Storm</text></navLabel><content src="text/two%20b.xhtml#x"/></navPoint></navMap></ncx>',
        "OEBPS/nav.xhtml": "<html><body><nav><a href='text/one.xhtml'>Contents entry</a></nav></body></html>",
        "OEBPS/text/one.xhtml": '''<html><head><title>x</title><style>p{}</style></head><body><h1>Chapter 1</h1><h2>Dusk</h2>
          <p>He climbed the <i>stairs</i>,<br/>every evening.<a epub:type="noteref" href="#n">12</a></p><p>* * *</p><div>Caf&eacute; was clo&#173;sed.</div><script>bad()</script></body></html>''',
        "OEBPS/text/two b.xhtml": "<html><body><p>The fog came early.</p></body></html>", **extra})


def test_epub_follows_the_spine_and_names_chapters():
    d = read_document(_epub(), "book.epub")
    assert (d["title"], d["author"], d["chapters"]) == ("The Lighthouse", "A. Keeper", 2)
    c = parse_text(d["text"])
    assert [x["title"] for x in c] == ["Chapter 1: Dusk", "The Storm"]
    assert [p["text"] for p in c[0]["paragraphs"]] == ["He climbed the stairs, every evening.", "Caf\u00e9 was closed."]
    assert "12" not in d["text"] and "bad" not in d["text"] and "Contents entry" not in d["text"]


def test_word_headings_come_from_the_styles_built_in_names():
    p = lambda s, st="": f'<w:p><w:pPr><w:pStyle w:val="{st}"/></w:pPr>{s}</w:p>'  # noqa: E731
    r = lambda s: f"<w:r><w:t>{s}</w:t></w:r>"  # noqa: E731
    data = _zip({
        # a German Word calls the style "berschrift1"; its built-in name stays English
        "word/styles.xml": f'<w:styles {W}><w:style w:styleId="T"><w:name w:val="Title"/></w:style><w:style w:styleId="berschrift1"><w:name w:val="heading 1"/></w:style><w:style w:styleId="V1"><w:name w:val="toc 1"/></w:style></w:styles>',
        "word/document.xml": f'<w:document {W}><w:body>{p(r("My Course"), "T")}{p(r("Intro 3"), "V1")}{p(r("Intro"), "berschrift1")}'
                             f'{p(r("Hello ") + "<w:del><w:r><w:delText>old</w:delText></w:r></w:del>" + r("world."))}{p("")}<w:tbl><w:tr><w:tc>{p(r("In a table."))}</w:tc></w:tr></w:tbl></w:body></w:document>'})
    d = read_document(data, "x.docx")
    assert d["title"] == "My Course" and d["text"] == "# Intro\n\nHello world.\n\nIn a table."


def _pdf_file(pages: list[list[str]], outline: list[tuple[str, int]] = (), password: str = "") -> bytes:
    from pypdf import PdfWriter
    from pypdf.generic import DecodedStreamObject, DictionaryObject, NameObject
    w = PdfWriter()
    font = w._add_object(DictionaryObject({NameObject("/Type"): NameObject("/Font"), NameObject("/Subtype"): NameObject("/Type1"), NameObject("/BaseFont"): NameObject("/Helvetica")}))
    for ls in pages:
        pg = w.add_blank_page(600, 800)
        st = DecodedStreamObject()
        st.set_data(("BT /F1 12 Tf 14 TL 50 750 Td " + " ".join(f"({x}) Tj T*" for x in ls) + " ET").encode("latin-1"))
        pg[NameObject("/Contents")] = w._add_object(st)
        pg[NameObject("/Resources")] = DictionaryObject({NameObject("/Font"): DictionaryObject({NameObject("/F1"): font})})
    for name, n in outline:
        w.add_outline_item(title=name, page_number=n)
    if password:
        w.encrypt(password, algorithm="RC4-128")
    b = io.BytesIO()
    w.write(b)
    return b.getvalue()


BODY = ["The keeper climbed the stairs every evening at dusk, all one hun-", "dred and twelve of them, counting each step out loud as he went", "up to the lamp.",
        "At the top he trimmed the wick and wiped the great lens clean and", "waited for the first ship."]


def test_pdf_joins_lines_and_uses_the_outline():
    pages = [["The Lighthouse", *(["Dusk"] if i == 0 else ["Storm"] if i == 2 else []), *BODY, "printed on Monday", f"book.html {i + 1}/4"] for i in range(4)]
    d = read_document(_pdf_file(pages, [("Dusk", 0), ("Storm", 2)]), "the_lighthouse.pdf")
    c = parse_text(d["text"])
    assert d["title"] == "the lighthouse" and d["notes"]
    assert [x["title"] for x in c] == ["Dusk", "Storm"]
    assert c[0]["paragraphs"][0]["text"].startswith("The keeper climbed") and "one hundred and twelve" in d["text"]
    assert len(c[0]["paragraphs"]) == 4 and "The Lighthouse" not in d["text"] and "Monday" not in d["text"]      # running head and page numbers left out


def test_pdf_paragraph_across_pages():
    s = _pdf_paragraphs([["He walked along the shore for a very long time and then he", "2"], ["stopped.", "3"], ["Then he left again.", "4"]], {})
    assert s.items == [("p", "He walked along the shore for a very long time and then he stopped."), ("p", "Then he left again.")]


@pytest.mark.parametrize("data,name,says", [
    (lambda: _pdf_file([[], [], []]), "scan.pdf", "OCR"),
    (lambda: _pdf_file([BODY], password="secret"), "locked.pdf", "password"),
    (lambda: b"%PDF-1.7 nonsense", "bad.pdf", "damaged"),
    (lambda: b"not a zip", "bad.epub", "damaged"),
    (lambda: _zip({"a": "b"}), "bad.docx", "damaged"),
    (lambda: _epub(**{"META-INF/encryption.xml": "<e/>", "META-INF/rights.xml": "<r/>"}), "drm.epub", "DRM"),
    (lambda: _zip({"word/document.xml": '<!DOCTYPE x [<!ENTITY a "aaaa">]><x>&a;</x>'}), "bomb.docx", "does not read"),
    (lambda: b"x", "old.doc", ".docx"), (lambda: b"x", "k.mobi", "EPUB"), (lambda: b"x", "pic.png", "EPUB"),
    (lambda: b"", "empty.txt", "empty"), (lambda: b" \n * * *", "blank.txt", "no text"),
])
def test_refusals_say_what_to_do(data, name, says):
    with pytest.raises(FireVoiceError) as e:
        read_document(data(), name)
    assert e.value.code == "bad_request" and says in e.value.message


def test_markdown_text_and_encodings():
    d = read_document(b"---\ntitle: x\n---\n# One\n**Bold** and [a link](http://x.y) with `code`.\n\n- first\n- snake_case_name\n\n```\ncode()\n```\n", "a.md")
    assert d["text"] == "# One\nBold and a link with code.\n\nfirst\n\nsnake_case_name"
    assert read_document("Caf\u00e9".encode("cp1252"), "a.txt")["text"] == "Caf\u00e9"
    assert read_document("Caf\u00e9".encode("utf-16"), "a.txt")["text"] == "Caf\u00e9"
    assert read_document(b"<title>A &amp; B</title><h1>One</h1><p>Two", "a.html")["title"] == "A & B"


def test_cancel():
    ev = threading.Event()
    ev.set()
    with pytest.raises(Cancelled):
        read_document(_epub(), "book.epub", ev)


def test_sentences_are_not_chapters():
    t = "Part of me wanted to go.\n\nPart I liked the most.\n\nPart two of the plan failed.\n\nPART II\n\nx\n\nChapter Twenty-One: Home\n\ny\n\nChapter 3 The Storm\n\nz"
    assert [c["title"] for c in parse_text(t)] == ["Chapter 1", "PART II", "Chapter Twenty-One: Home", "Chapter 3 The Storm"]


def test_endpoint(svc):
    from fastapi.testclient import TestClient

    from firevoice.server import create_app
    c = TestClient(create_app(svc))
    d = c.post("/api/v1/documents/read", files={"file": ("book.epub", _epub())}).json()
    p = c.post("/api/v1/projects", json={"title": d["title"], "text": d["text"]}).json()
    assert [x["title"] for x in p["chapters"]] == ["Chapter 1: Dusk", "The Storm"]
    r = c.post("/api/v1/documents/read", files={"file": ("x.doc", b"x")})
    assert r.status_code == 400 and ".docx" in r.json()["error"]["message"]
