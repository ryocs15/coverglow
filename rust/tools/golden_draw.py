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


def noise(rnd, w, h, mode, alphas=(0, 255)):
    """Random pixels; a third each: fully transparent, opaque, anything between."""
    n = len(mode)
    px = []
    for _ in range(w * h):
        p = [rnd.randint(0, 255) for _ in range(n)]
        if mode in ("RGBA", "L"):
            p[-1] = rnd.choice((alphas[0], alphas[1], p[-1]))
        px.append(tuple(p) if n > 1 else p[0])
    img = Image.new(mode, (w, h))
    img.putdata(px)
    return img


@part
def image(px):
    """Pasting, compositing and channel maths."""
    rnd, out = random.Random(2), []
    for i in range(24):
        w, h = (1, 1) if i == 0 else (rnd.randint(1, 40), rnd.randint(1, 30))
        sw, sh = (w, h) if i % 3 == 0 else (rnd.randint(1, 30), rnd.randint(1, 30))
        x, y = rnd.randint(-10, 25), rnd.randint(-10, 20)
        a, b = noise(rnd, w, h, "RGBA"), noise(rnd, sw, sh, "RGBA")
        m, m2 = noise(rnd, sw, sh, "L"), noise(rnd, sw, sh, "L")
        rgb = noise(rnd, w, h, "RGB")
        ink = tuple(rnd.randint(0, 255) for _ in range(3)) + (rnd.choice((255, 200)),)
        res = {}

        def on_a(f):
            c = a.copy()
            f(c)
            return px.add(c)
        res["composite"] = on_a(lambda c: c.alpha_composite(b, (x, y)))
        res["paste"] = on_a(lambda c: c.paste(b, (x, y)))
        res["paste_masked"] = on_a(lambda c: c.paste(b, (x, y), m))
        d = a.copy()
        ImageDraw.Draw(d).draw.draw_bitmap((x, y), m.im, ImageDraw.Draw(d)._getink(ink)[0])
        res["fill_mask"] = px.add(d)
        res["crop"] = px.add(a.crop((x, y, x + sw, y + sh)))
        res["crop_rgb"] = px.add(rgb.crop((x, y, x + sw, y + sh)))
        solid = Image.new("RGBA", (sw, sh), ink[:3] + (255,))
        solid.putalpha(m)
        res["solid"] = px.add(solid)
        res["alpha"] = px.add(a.getchannel("A"))
        res["rgba"] = px.add(rgb.convert("RGBA"))
        a2, rgb2 = noise(rnd, w, h, "RGBA"), noise(rnd, w, h, "RGB")
        for t in (0.45, 0.5, 0.58):
            res[f"blend {t}"] = px.add(Image.blend(a, a2, t))
            res[f"blend_rgb {t}"] = px.add(Image.blend(rgb, rgb2, t))
        res["multiply"], res["lighter"] = px.add(ImageChops.multiply(m, m2)), px.add(ImageChops.lighter(m, m2))
        res["subtract"], res["invert"] = px.add(ImageChops.subtract(m, m2)), px.add(ImageChops.invert(m))
        out.append({"a": px.add(a), "b": px.add(b), "m": px.add(m), "m2": px.add(m2), "rgb": px.add(rgb),
                    "a2": px.add(a2), "rgb2": px.add(rgb2), "x": x, "y": y, "ink": ink, "out": res})
    return out


FILTERS = {"box": Image.Resampling.BOX, "bilinear": Image.Resampling.BILINEAR,
           "bicubic": Image.Resampling.BICUBIC, "lanczos": Image.Resampling.LANCZOS}


@part
def scale(px):
    """Resizing and blurring."""
    rnd, out = random.Random(3), []
    sizes = [((200, 200), (120, 120)), ((200, 200), (48, 48)), ((97, 97), (69, 69)), ((1, 1), (120, 120)),
             ((64, 36), (48, 48)), ((160, 40), (40, 10)), ((30, 200), (30, 20)), ((200, 30), (20, 30)),
             ((40, 400), (39, 20)), ((13, 7), (52, 28)), ((1, 24), (37, 24)), ((300, 5), (3, 1))]
    for mode in ("L", "RGB"):
        for (w, h), size in sizes:
            src = noise(rnd, w, h, mode)
            at = px.add(src)
            for name, f in FILTERS.items():
                out.append({"op": name, "src": at, "size": size, "out": px.add(src.resize(size, f))})
        for w, h in ((60, 45), (1, 1), (3, 20), (9, 2), (130, 70)):
            src = noise(rnd, w, h, mode)
            at = px.add(src)
            for sigma in (0.5, 1.5, 2.1, 3, 3.5, 4.5, 5.25, 6.75, 9, 13.5):
                out.append({"op": "blur", "src": at, "sigma": sigma,
                            "out": px.add(src.filter(ImageFilter.GaussianBlur(sigma)))})
    return out


@part
def shapes(px):
    """ImageDraw's filled shapes on a mask."""
    rnd, out = random.Random(4), []

    def draw(op, size, **args):
        m = Image.new("L", size, 0)
        d = ImageDraw.Draw(m)
        try:
            if op == "ellipse":
                d.ellipse(args["box"], fill=255)
            elif op == "rounded":
                d.rounded_rectangle(args["box"], radius=args["r"], fill=255)
            else:
                d.line(args["points"], fill=255, width=args["width"], joint="curve")
        except ValueError:
            return   # turned inside out: Pillow refuses
        out.append({"op": op, **args, "out": px.add(m)})
    for i in range(150):
        w, h = rnd.randint(1, 120), rnd.randint(1, 120)
        x0, y0 = rnd.uniform(-12, w * .6), rnd.uniform(-12, h * .6)
        bw, bh = rnd.choice(((1, 1), (rnd.uniform(0, 5), rnd.uniform(0, 60)), (rnd.uniform(0, 130),) * 2,
                             (rnd.uniform(0, 130), rnd.uniform(0, 130)), (rnd.randint(0, 6), rnd.randint(0, 6))))
        box = (x0, y0, x0 + bw, y0 + bh)
        if i % 3 == 0:
            box = tuple(map(round, box))
        draw("ellipse", (w, h), box=box)
        for r in (0, rnd.uniform(0, 3), rnd.uniform(3, 40), min(bw, bh) / 2, min(bw, bh) / 2 - 0.4, 200):
            draw("rounded", (w, h), box=box, r=r)
    for sc in (0.6, 0.75, 1, 1.5, 1.8):
        w, h = math.ceil((332 + 36 + 4) * sc) * 4, math.ceil(16 * sc) * 4
        for amp in (0, 0.25, 1.5, 3, 5.25):
            pts = [(xb, h / 2 + amp * sc * 4 * math.sin(2 * math.pi * (xb / (4 * sc)) / 36))
                   for xb in range(0, w + 1, 3)]
            draw("line", (w, h), points=pts, width=max(1, round(4 * sc * 4)))
    for _ in range(40):   # sharp turns
        pts = [(rnd.uniform(-5, 90), rnd.uniform(-5, 70)) for _ in range(rnd.randint(2, 6))]
        draw("line", (80, 60), points=pts, width=rnd.choice((2, 3, 4, 5, 8, 9, 14)))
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
