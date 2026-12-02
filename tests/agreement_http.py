"""Run against a local API, using curl and Poppler's pdftotext."""
import subprocess
import sys
from pathlib import Path
from xml.etree import ElementTree

root = Path(__file__).resolve().parents[1]
fixture = root / "examples" / "mau-bien-ban-thoa-thuan.docx"
base_url = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:3000"
pdf = subprocess.check_output([
    "curl", "--fail", "--silent", "--show-error", "--max-time", "120",
    "-F", f"file=@{fixture}", f"{base_url.rstrip('/')}/convert",
])
assert pdf.startswith(b"%PDF-")
bbox = subprocess.check_output(["pdftotext", "-bbox", "-", "-"], input=pdf)
pages = ElementTree.fromstring(bbox).findall(".//{*}page")
assert len(pages) == 2, f"Expected 2 pages, got {len(pages)}"

words = [p.findall(".//{*}word") for p in pages]
page_text = [" ".join(w.text or "" for w in page_words) for page_words in words]
for fee in ("500.000", "800.000"):
    assert fee in page_text[0], f"Fee {fee} missing on page 1"
for caption in ("(ký, ghi rõ họ tên)", "(ký, đóng dấu)"):
    assert caption in page_text[1], f"Signature caption {caption} missing on page 2"

# The reference was exported with LibreOffice and Liberation Serif.
# A one-point tolerance accommodates minor differences in PDF text metrics.
dots = [w for w in words[0] if w.text == "…" * 25 + ".."]
assert len(dots) == 4, f"Expected four intact fill-in lines, got {len(dots)}"
for word in dots:
    for attr, reference in (("xMin", 201.9), ("xMax", 533.4)):
        measured = float(word.attrib[attr])
        assert abs(measured - reference) < 1, f"{attr}: {measured}, expected {reference}"
print("OK: two pages, four fill-in lines, fee table and both signature captions")
