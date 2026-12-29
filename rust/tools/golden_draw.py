"""Draw fixed inputs with the frozen Python app (1.4.1) and write the pixels for the Rust tests.

Writes rust/tests/golden/draw/<part>.json (the cases) and <part>.bin (their pixels, one after the
other). Not committed: text depends on the fonts of this PC. Like golden.py it imports a copy of the
app from a temp folder, so the real config, covers and history are never loaded.
    python rust/tools/golden_draw.py [part ...]      no part: all
"""
import json
import math
import os
import random
import shutil
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "rust", "tests", "golden", "draw")
TMP = tempfile.mkdtemp()
shutil.copy(os.path.join(ROOT, "coverglow.py"), TMP)
shutil.copytree(os.path.join(ROOT, "fonts"), os.path.join(TMP, "fonts"))
with open(os.path.join(TMP, "config.json"), "w", encoding="utf-8") as f:
    json.dump({"lang": "en", "startup": False, "memory": False, "toast": False}, f)
sys.path.insert(0, TMP)
import coverglow as s  # noqa: E402
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont  # noqa: E402

PARTS = {}


def part(f):
    PARTS[f.__name__] = f
    return f


class Pixels:
    """The .bin file of one part."""

    def __init__(self):
        self.data = bytearray()

    def add(self, img, size=None, n=None):
        """Store a PIL image (or raw bytes with size and n); returns where it is."""
        raw = img if isinstance(img, bytes) else img.tobytes()
        w, h = size or img.size
        at = len(self.data)
        self.data += raw
        return {"at": at, "w": w, "h": h, "n": n or len(img.getbands())}


@part
def ft(px):
    """Text masks straight from Pillow's font engine."""
    latin = ["Golden Hour Drive", "AVATAR Tokyo, To. We're", "ŞİMDİ ÇALIYOR · DURAKLATILDI",
             "İstanbul'da ğüşöç", "3:34 0:12", "%100", "The Paper Moons…", ""]
    fonts = [(n, latin, False) for n in ("segoeui.ttf", "seguisb.ttf")]
    fonts += [(os.path.join(ROOT, "fonts", n), latin, False) for n in
              ("Geist-Regular.ttf", "Geist-SemiBold.ttf", "Poppins-Light.ttf", "Poppins-Medium.ttf")]
    fonts += [("YuGothM.ttc", ["夜明けのうた", "東京"], False), ("msgothic.ttc", ["夜明けのうた"], False),
              ("malgun.ttf", ["안녕하세요"], False), ("msyh.ttc", ["你好世界"], False),
              ("LeelawUI.ttf", ["สวัสดี"], False), ("seguisym.ttf", ["♫☾★"], False),
              ("seguiemj.ttf", ["🎵🔥😀", "❤", "🎵a"], True),
              ("SegoeIcons.ttf", ["\uF5B0", "\uE769\uE892\uE893\uE8B1"], False)]
    out = []
    for name, texts, color in fonts:
        path = os.path.join(s.FONT_DIR, name)
        if not os.path.exists(path):
            print("  no", name)
            continue
        for size in (6, 8, 10, 11, 12, 13, 14, 15, 17, 18, 19, 21, 24, 28, 34, 41, 51):
            f = ImageFont.truetype(path, size)
            for text in texts:
                for start in ((0, 0), (0.3, 0.6)):
                    m, off = f.getmask2(text, "RGBA" if color else "L", anchor="ls", ink=0x4020C8FF, start=start)
                    raw = bytes(m) if not color else bytes(v for p in m for v in p)
                    out.append({"font": path, "size": size, "text": text, "color": color, "start": start,
                                "len": f.getlength(text, "RGBA" if color else ""), "metrics": f.getmetrics(),
                                "offset": off, **px.add(raw, m.size, 4 if color else 1)})
    return out


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for name in sys.argv[1:] or PARTS:
        t0, pixels = time.time(), Pixels()
        cases = PARTS[name](pixels)
        with open(os.path.join(OUT, name + ".json"), "w", encoding="utf-8") as f:
            json.dump(cases, f, ensure_ascii=False)
        with open(os.path.join(OUT, name + ".bin"), "wb") as f:
            f.write(pixels.data)
        print(f"{name}: {len(cases)} cases, {len(pixels.data) // 1024} KB, {time.time() - t0:.1f} s")
    shutil.rmtree(TMP, ignore_errors=True)
