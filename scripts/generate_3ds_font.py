#!/usr/bin/env python3
"""Rebuild the checked-in DejaVu UI subset (development-only Pillow dependency)."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
font_path=Path('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf')
output=bytearray()
for size,width,height in [(12,12,16),(16,16,20),(22,24,28)]:
    font=ImageFont.truetype(str(font_path),size)
    output.extend(round(font.getlength(chr(c))) for c in range(32,127))
    for c in range(32,127):
        image=Image.new('L',(width,height));ImageDraw.Draw(image).text((0,0),chr(c),font=font,fill=255)
        output.extend(image.tobytes())
Path('platform/3ds/assets/ui-font.bin').write_bytes(output)
