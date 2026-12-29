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


@part
def painter(px):
    """Coverglow's own helpers: rr(), the neumorphic buttons, rounded covers, glass."""
    rnd, out = random.Random(5), []
    for sc in (0.6, 1, 1.5, 1.8):
        # a card with see-through corners on nothing, like the widget's
        w, h = round(150 * sc), round(110 * sc)
        card = Image.linear_gradient("L").resize((w, h))
        card = Image.merge("RGBA", (card, card.transpose(Image.Transpose.FLIP_LEFT_RIGHT), card, s._rr_mask(
            w, h, 0, 0, w, h, 20 * sc)))
        at = px.add(card)
        boxes = [(10, 10, 62, 62, 0, True), (20.3, 30.7, 100.2, 88.9, 21.3, False), (40, 40, 58, 58, 0, True),
                 (-9, -7, 30, 32, 12, False), (120, 90, 172, 142, 0, True), (5, 5, 5.3, 80, 2, False),
                 (30, 50, 120, 54, 2, False), (60, 20, 60.8, 70, 0, False), (12.5, 60.1, 48.9, 96.5, 0, True),
                 (200, 10, 240, 50, 5, False)]
        for ui, looks in (("material", [(False, False)]), ("shadcn", [(False, False)]),
                          ("neu", [(False, False), (True, False), (False, True)])):
            for glass, clear in looks:
                s.set_style(ui, sc)
                p = s.build_neu(True, (0.58, 0.6))
                s.STYLE.update(hi=p["hi"], lo=p["lo"], surf=p["surface"], glass=glass, clear=clear)
                style = {"ui": ui, "scale": sc, "glass": glass, "clear": clear}
                for box in boxes:
                    b = [v * sc for v in box[:5]]
                    near, far = p["surface"], p["primary"]
                    ops = [("rr", {"color": far, "alpha": a}) for a in (255, 110, 26)] + [("rr", {"color": near, "alpha": 255})]
                    if ui == "neu" and min(b[2] - b[0], b[3] - b[1]) > 4:   # Pillow refuses thinner buttons
                        ops += [("btn", {"color": c, "pressed": q}) for c in (near, far) for q in (False, True)]
                        ops += [("raise", {}), ("inset", {}), ("glass", {})]
                    for op, args in ops:
                        img = card.copy()
                        if op == "rr":
                            s.rr(img, *b, args["color"], alpha=args["alpha"], ellipse=box[5])
                        elif op == "btn":
                            s.neu_btn(img, *b, args["color"], ellipse=box[5], pressed=args["pressed"])
                        else:
                            {"raise": s.neu_raise, "inset": s.neu_inset, "glass": s.neu_glass}[op](img, *b, ellipse=box[5])
                        out.append({"op": op, **style, **args, "box": b, "ellipse": box[5], "src": at, "out": px.add(img)})
                if not glass and not clear:
                    for cw, ch in ((200, 200), (1, 1), (90, 41), (33, 120)):
                        cover = noise(rnd, cw, ch, "RGB")
                        size, r = round(120 * sc), 20 * sc
                        out.append({"op": "cover", **style, "size": size, "r": r, "src": px.add(cover),
                                    "out": px.add(s.rounded_image(cover, size, r))})
    small = noise(rnd, 160, 90, "RGB").filter(ImageFilter.GaussianBlur(3))
    at = px.add(small)
    for mon, x, y, w, h in (((0, 0), 100, 50, 200, 90), ((-640, 10), -630, 13, 57, 33), ((0, 0), 550, 300, 200, 120),
                            ((0, 0), -30, -9, 100, 60), ((0, 0), 2, 6, 40, 40)):
        out.append({"op": "glass_crop", "mon": mon, "at": [x, y, w, h], "src": at,
                    "out": px.add(s._glass_crop(small, mon, x, y, w, h))})
    return out


TEXTS = ["Golden Hour Drive", "AVATAR Tokyo, To. We're", "ŞİMDİ ÇALIYOR · DURAKLATILDI", "İstanbul'da ğüşöç", "",
         "夜明けのうた", "안녕하세요 world", "你好世界 abc", "สวัสดี", "नमस्ते", "🎵🔥 mix ❤️", "e\u0301a\u0308 Beyonce\u0301",
         "👨‍👩‍👧 family", "\u0378?", "★☾♫ → ½", "Кино — Группа крови", "مرحبا", "a\u200bb", "%45", "3:34",
         "A Very Long Title That Never Ends (Remastered 2011) [feat. Somebody Else]",
         "とても長い曲のタイトルは二行に分けられます そして続く", "   spaced   out   "]


@part
def text(px):
    """TextFont through Drawer.text, with fallback fonts; fitting and wrapping."""
    rnd, out = random.Random(6), []
    for ui in ("material", "shadcn", "neu"):
        for sc in (1, 1.5):
            s.set_style(ui, sc)
            for name, size in (("segoeui.ttf", 12), ("seguisb.ttf", 19), ("segoeui.ttf", 14), ("seguisb.ttf", 11),
                               ("seguisb.ttf", 34), ("segoeui.ttf", 10)):
                font = s.TextFont(name, size, sc, bold=name == "seguisb.ttf")
                for t in TEXTS:
                    w, h = min(420, math.ceil(font.getlength(t)) + 30), font.asc + font.desc + 14
                    grey = Image.linear_gradient("L").resize((w, h))
                    img = Image.merge("RGBA", (grey, grey, grey, grey.rotate(180)))
                    at = px.add(img)
                    anchor = rnd.choice(("la", "lm", "mm", "rm"))
                    x = {"l": rnd.uniform(0, 20), "m": w / 2 + rnd.random(), "r": w - rnd.uniform(1, 9)}[anchor[0]]
                    y = rnd.uniform(0, 9) if anchor[1] == "a" else h / 2 + rnd.random()
                    if rnd.random() < 0.15:   # starts outside the image: another path in Drawer.text
                        x = -rnd.uniform(0.1, 9)
                    fill = tuple(rnd.randint(0, 255) for _ in range(3)) + (255,)
                    s.Drawer(img).text((x, y), t, font=font, fill=fill, anchor=anchor)
                    widths = [rnd.uniform(5, 260) for _ in range(6)]
                    out.append({"ui": ui, "scale": sc, "bold": font.bold, "px": size, "text": t, "x": x, "y": y,
                                "anchor": anchor, "fill": fill, "len": font.getlength(t), "asc": font.asc,
                                "desc": font.desc, "src": at, "out": px.add(img), "widths": widths,
                                "fit": [s.fit_text(t, font, v) for v in widths],
                                "wrap": [s.wrap_text(t, font, v, 1 + i % 3) for i, v in enumerate(widths)]})
    path = os.path.join(s.FONT_DIR, "SegoeIcons.ttf")
    if os.path.exists(path):
        for size in (18, 19, 24, 26, 40):
            for sc in (0.6, 1, 1.5):
                font = ImageFont.truetype(path, max(6, round(size * sc)))
                for glyph in "\uF5B0\uE769\uE892\uE893\uE8B1\uE8EE\uE8ED\uE8D6\uE8A7\uE946\uEB52\uEB51\uE74F\uE767":
                    img = Image.new("RGBA", (70, 70), (20, 40, 60, rnd.choice((0, 128, 255))))
                    at, x, y = px.add(img), rnd.uniform(30, 40), rnd.uniform(30, 40)
                    s.Drawer(img).text((x, y), glyph, font=font, fill=(250, 200, 90, 255), anchor="mm")
                    out.append({"icon": glyph, "px": size, "scale": sc, "x": x, "y": y, "src": at, "out": px.add(img)})
    return out


def abstract_cover(rnd, n=300, blur=9):
    """A made-up album cover: a gradient with circles."""
    rc = lambda: tuple(rnd.randint(0, 255) for _ in range(3))  # noqa: E731
    c1, c2, c3 = rc(), rc(), rc()
    img = Image.new("RGB", (n, n), c1)
    d = ImageDraw.Draw(img)
    for i in range(n):
        d.line((0, i, n, i), fill=tuple(round(a + (b - a) * i / n) for a, b in zip(c1, c2)))
    for _ in range(7):
        r, x, y = rnd.randint(n // 10, n // 3), rnd.randint(0, n), rnd.randint(0, n)
        d.ellipse((x - r, y - r, x + r, y + r), fill=rnd.choice((c2, c3)))
    return img.filter(ImageFilter.GaussianBlur(blur)) if blur else img


@part
def seed(px):
    """The colour taken from a cover."""
    rnd = random.Random(7)
    covers = [abstract_cover(rnd, rnd.choice((64, 150)), rnd.choice((0, 5))) for _ in range(50)]
    covers += [noise(rnd, 48, 48, "RGB"), noise(rnd, 90, 20, "RGB"), noise(rnd, 1, 1, "RGB"),
               abstract_cover(rnd).resize((2000, 10)), abstract_cover(rnd, 640, 18)]
    covers += [Image.new("RGB", (30, 30), c) for c in ((255, 0, 0), (0, 0, 0), (255, 255, 255), (128, 128, 128), (3, 3, 9))]
    two = Image.new("RGB", (64, 64), (250, 240, 30))
    two.paste((20, 20, 160), (0, 0, 64, 33))
    grey = Image.linear_gradient("L").convert("RGB")
    return [{"src": px.add(c), "seed": s.seed_from_image(c)} for c in covers + [two, grey]]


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
