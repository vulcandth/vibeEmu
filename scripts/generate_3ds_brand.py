#!/usr/bin/env python3
"""Generate embedded RGBA copies of the repository logo (host-only Pillow)."""
from pathlib import Path
from PIL import Image
source=Image.open('gfx/vibeEmu_logo_no_text_407px.png').convert('RGBA')
for size in [28,72]:
    Path(f'platform/3ds/assets/logo-{size}.rgba').write_bytes(source.resize((size,size),Image.Resampling.LANCZOS).tobytes())

Path("platform/3ds/assets/app-icon.png").write_bytes(Path("gfx/app_icons/png/48x48.png").read_bytes())
