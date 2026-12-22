"""Original synthetic rasters. Only fixture regeneration needs Pillow."""
from pathlib import Path
import struct
import zlib


def png(width, height, rgb=(30, 86, 240), gradient=False):
    def chunk(tag, body):
        return (struct.pack(">I", len(body)) + tag + body
                + struct.pack(">I", zlib.crc32(tag + body)))
    header = struct.pack(">2I5B", width, height, 8, 2, 0, 0, 0)
    row = (b"".join(bytes([x * 255 // width, 86, 240]) for x in range(width))
           if gradient else bytes(rgb) * width)
    stream = zlib.compressobj(2)
    data = b"".join(stream.compress(b"\0" + row) for _ in range(height)) + stream.flush()
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", data) + chunk(b"IEND", b"")


if __name__ == "__main__":
    from PIL import Image, TiffImagePlugin
    folder = Path("fixtures/images")
    folder.mkdir(exist_ok=True)
    scene = Image.new("RGB", (160, 90), "blue")
    scene.paste("red", (0, 0, 40, 90))
    scene.save(folder/"tiles.png")
    for suffix in ["bmp", "tiff", "webp"]:
        scene.save(folder/f"tiles.{suffix}", lossless=True)
    exif = Image.Exif()
    exif[271], exif[272], exif[274] = "Canon", "Synthetic 6", 7
    rational = TiffImagePlugin.IFDRational
    exif[34665] = {36867:"2026:03:15 14:15:16", 33434:rational(1,125),
                   33437:rational(28,10), 34855:400, 37386:rational(35,1),
                   42033:"excluded-serial", 40961:1}
    exif[34853] = {1:"N", 2:(rational(11),rational(12),rational(13))}
    scene.save(folder/"rotated.jpg",exif=exif,quality=98,subsampling=0)
    overlay=Image.new("RGBA",(100,100),(255,0,0,0))
    overlay.paste((0,0,255,255),(0,0,40,100))
    overlay.paste((0,255,0,128),(40,0,60,100))
    overlay.save(folder/"alpha.png")
    Image.new("RGB",(32,32),"red").save(folder/"motion.gif",save_all=True,
        append_images=[Image.new("RGB",(32,32),"blue")],duration=100,loop=0)
    (folder/"gradient.png").write_bytes(png(512,32,gradient=True))
    (folder/"blank.png").write_bytes(png(32,32,(230,230,230)))
    (folder/"blue.png").write_bytes(png(64,64,(0,0,255)))
    (folder/"red.png").write_bytes(png(64,64,(255,0,0)))
    (folder/"near.png").write_bytes(png(64,64,(10,20,246)))
    (folder/"oversize.png").write_bytes(png(40000,1))
    (folder/"vector.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="1920px" height="1080"/>',encoding="utf8")
