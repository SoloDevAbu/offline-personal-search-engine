"""Original fixture corpus. Pillow and DejaVu are needed only for regeneration."""
from pathlib import Path
import json
from PIL import Image, ImageDraw, ImageFont
from pdf_fixture import stream

out=Path("fixtures/ocr")
out.mkdir(exist_ok=True)
truth={}

def screenshot(name, text, size=28, ink="black", paper="white", rotate=False, mono=False):
    font=ImageFont.truetype("DejaVuSansMono.ttf" if mono else "DejaVuSans.ttf",size)
    image=Image.new("RGBA" if paper is None else "RGB",(960,240),paper)
    d=ImageDraw.Draw(image)
    d.multiline_text((32,35),text,font=font,fill=ink,spacing=11)
    if name=="light.png":
        d.rectangle((0,0,959,21),fill="blue")
    if rotate:
        meta=Image.Exif()
        meta[274]=6
        image=image.transpose(Image.Transpose.ROTATE_90)
        image.save(out/name,exif=meta,quality=98)
    else:
        image.save(out/name)
    truth[name]=text
    return image

light=screenshot("light.png","Payment successful\nInvoice number 4729\nGitHub Actions")
screenshot("dark.png","Dashboard\nError 503: Service unavailable\nRetry request",22,"white","#202124")
screenshot("code.webp","const count = 1234;\nreturn count + 42;",18,mono=True)
screenshot("alpha.png","Transparent message",paper=None)
screenshot("rotated.jpg","Portrait receipt",rotate=True)
screenshot("faint.bmp","Balance due 123.45",24,"#888888","#aaaab0")
screenshot("small.gif","Network connection failed",14)
scan=screenshot("scan.tiff","Monthly invoice\nPayment received\nTotal 742.50",36)
(out/"truth.json").write_text(json.dumps(truth,indent=2)+"\n")

def pdf(name,pages):
    kids=b" ".join(b"%d 0 R"%(4+i*3) for i in range(len(pages)))
    objects=[b"<< /Type /Catalog /Pages 2 0 R >>",b"<< /Type /Pages /Kids ["+kids+b"] /Count %d >>"%len(pages),
             b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    for i,im in enumerate(pages):
        objects.append(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 480 120] /Resources << /Font << /F 3 0 R >> /XObject << /I %d 0 R >> >> /Contents %d 0 R >>"%(6+i*3,5+i*3))
        objects.append(stream(b"q 480 0 0 120 0 0 cm /I Do Q" if im else b"BT /F 18 Tf 12 65 Td (Original embedded chapter) Tj ET"))
        objects.append(stream((im or light).convert("L").tobytes(),b"/Type /XObject /Subtype /Image /Width 960 /Height 240 /ColorSpace /DeviceGray /BitsPerComponent 8"))
    data=bytearray(b"%PDF-1.5\n")
    offsets=[]
    for i,body in enumerate(objects):
        offsets.append(len(data))
        data.extend(b"%d 0 obj\n"%(i+1)+body+b"\nendobj\n")
    start=len(data)
    data.extend(b"xref\n0 %d\n0000000000 65535 f \n"%(len(objects)+1))
    for pos in offsets:
        data.extend(b"%010d 00000 n \n"%pos)
    data.extend(b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n"%(len(objects)+1,start)+b"%%EOF\n")
    (out/name).write_bytes(data)

pdf("single.pdf",[scan])
pdf("scans.pdf",[light,scan])
pdf("mixed.pdf",[None,scan])
