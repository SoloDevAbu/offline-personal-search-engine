"""Generate original, deterministic PDF fixtures with only the Python standard library."""
from pathlib import Path
import zlib


def stream(data, extra=b""):
    compressed = zlib.compress(data)
    return (b"<< " + extra + b" /Filter /FlateDecode /Length %d >>\nstream\n" % len(compressed)
            + compressed + b"\nendstream")


def document(pages, unsupported=False):
    kids = b" ".join(b"%d 0 R" % (6 + 2*i) for i in range(len(pages)))
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids ["+kids+b"] /Count %d >>" % len(pages),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /ToUnicode 4 0 R >>",
        stream(b"""/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Example) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Example def /CMapType 2 def
1 begincodespacerange
<00> <FF>
endcodespacerange
1 beginbfrange
<20> <7E> <0020>
endbfrange
2 beginbfchar
<E9> <00E9>
<80> <03A9>
endbfchar
endcmap CMapName currentdict /CMap defineresource pop end end"""),
        stream(b"\x66", b"/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8")
    ]
    for i, page in enumerate(pages):
        font = 5 if unsupported and i==len(pages)-1 else 3
        objects.append(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F %d 0 R >> /XObject << /Im 5 0 R >> >> /Contents %d 0 R >>" % (font, 7+2*i))
        data = b"q 24 0 0 24 36 730 cm /Im Do Q\n" if page is None else (
            b"BT /F 12 Tf 36 740 Td 15 TL " + b" T* ".join(
                b"<"+line.encode("latin1").hex().encode()+b"> Tj" for line in page.split("\n")) + b" ET")
        objects.append(stream(data))
    pdf = bytearray(b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, body in enumerate(objects, 1):
        offsets.append(len(pdf))
        pdf.extend(b"%d 0 obj\n" % i + body + b"\nendobj\n")
    start = len(pdf)
    pdf.extend(b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects)+1))
    for offset in offsets:
        pdf.extend(b"%010d 00000 n \n" % offset)
    pdf.extend(b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n" % (len(objects)+1, start))
    return bytes(pdf)+b"%%EOF\n"


if __name__ == "__main__":
    out = Path("fixtures/pdf")
    for name, pages in {
        "research": ["A field guide to local indexing.\nFirstleaf across", "boundaries\nCafé \x80: database   architecture and reliable storage.", None, "Finalleaf, invoice.\nMethods for machine learning on small devices."],
        "receipt": ["The receipt for distributed systems."],
        "scan": [None],
        "unsupported": ["hidden"],
        "partial": ["searchable", "hidden"],
    }.items():
        (out/(name+".pdf")).write_bytes(document(pages, name in ("unsupported", "partial")))
