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
s.STRINGS["tr"]["sl_hours"], s.STRINGS["en"]["sl_hours"] = "Saat", "Hours"  # as in golden.py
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


SONGS = {"plain": ("Golden Hour Drive", "The Paper Moons", "Coastline"),
         "long": ("A Very Long Title That Never Ends (Remastered 2011) [feat. Somebody Else]",
                  "An Artist With A Rather Long Name, And Friends", "The Complete Collection of Everything, Vol. 2"),
         "japanese": ("夜明けのうた そして続く長い物語のはじまり", "星野", "朝の光"), "emoji": ("🔥 Fuego 🎵", "Şebnem", "Ünlü"),
         "no album": ("Tidal Lines", "Nova Harbor", ""), "title only": ("Ad", "", ""), "unnamed": ("", "Somebody", "X")}
VIEW = {"track": "live", "song": "plain", "playing": True, "shuffle": False, "repeat": 0, "liked": False,
        "can_like": True, "hover": None, "pressed": None, "volume": None, "sleep": None, "play_r": 28.0, "cover": True}
LOOK = {"ui": "material", "light": False, "accent": "auto", "bg": "solid", "scale": 1, "lang": "en"}
STRIP = {"frac": 0.33, "shown": 70, "end": 214, "amp": 3.0, "phase": 0.0, "active": False}


def widget_states():
    """(name, look, view, strip) of every picture."""
    views = {"playing": {}, "paused": {"playing": False, "play_r": 16.0}, "no track": {"track": "none", "playing": False},
             "offline": {"track": "offline", "playing": False}, "no cover": {"cover": False}}
    views |= {f"song {n}": {"song": n} for n in SONGS}
    views |= {f"hover {h}": {"hover": h} for h in
              ("art", "like", "artist", "album", "seek", "shuffle", "repeat", "prev", "play", "next")}
    views |= {f"press {h}": {"hover": h, "pressed": h} for h in ("prev", "play", "next")}
    views |= {f"offline hover {h}": {"track": "offline", "playing": False, "hover": h} for h in ("open", "art", "artist")}
    views |= {f"volume {v}": {"volume": v, "hover": "art"} for v in (0, 45, 100)}
    views |= {"sleep": {"sleep": 25}, "liked": {"liked": True}, "no likes": {"can_like": False},
              "modes 1": {"shuffle": True, "repeat": 1}, "modes 2": {"shuffle": True, "repeat": 2, "hover": "repeat"},
              "morphing": {"play_r": 21.3}}
    strips = [{}, {"frac": 0.0, "shown": 0}, {"frac": 0.004, "shown": 0.9}, {"frac": 0.996, "shown": 213}, {"frac": 1.0, "shown": 214},
              {"amp": 0.0}, {"amp": 1.1, "phase": 17.3}, {"active": True, "phase": 35.9}, {"frac": 0.5, "shown": 3661.9, "end": 7322},
              {"frac": 0.0, "shown": 0, "end": 0}]
    out, i = [], 0

    def add(name, look, view):
        nonlocal i
        out.append((name, LOOK | look, VIEW | view, STRIP | strips[i % len(strips)]))
        i += 1
    for ui in ("material", "shadcn", "neu"):
        for name, view in views.items():
            add(f"{ui}: {name}", {"ui": ui}, view)
        for light in (False, True):
            for bg in ("solid", "glass", "clear"):
                for scale in (1, 1.5):
                    add(f"{ui}: light={light} {bg} x{scale}", {"ui": ui, "light": light, "bg": bg, "scale": scale},
                        {"shuffle": True, "hover": "next"})
                add(f"{ui}: light={light} {bg} pressed", {"ui": ui, "light": light, "bg": bg}, {"pressed": "prev", "repeat": 1})
            for accent in ("blue", "mono"):
                add(f"{ui}: light={light} {accent}", {"ui": ui, "light": light, "accent": accent}, {})
            for scale in (0.6, 1.8):
                add(f"{ui}: light={light} x{scale}", {"ui": ui, "light": light, "scale": scale}, {"song": "long"})
        for name in ("playing", "offline", "no track", "sleep"):
            add(f"{ui}: Turkish {name}", {"ui": ui, "lang": "tr"}, views[name])
    return out


def canvas(sc, with_list=False):
    """A little larger than the card (the real one also has room for the largest size)."""
    high = s.TOTAL_H if with_list else s.MAIN_H
    return round((s.W + 8) * sc), round((high + 8) * sc)


class WidgetApp:
    """The real App, drawing any state asked for."""

    def __init__(self):
        from types import SimpleNamespace
        self.ns = SimpleNamespace
        self.a = a = s.App()
        a.cfg.save = lambda: None
        a._save_stats = lambda: None
        a.media.command = lambda *x, **k: None

    def set(self, look, view, strip, cover, behind, with_list=False):
        a, sc = self.a, look["scale"]
        s.LANG = look["lang"]
        a.cfg.update(theme="light" if look["light"] else "dark", accent=look["accent"], bg=look["bg"], ui=look["ui"],
                     show_queue=False, scale=1.0)
        a.dpi, a.light, a.mini, a.marq = sc, look["light"], look.get("mini", False), None
        a.WMAX, a.HMAX = canvas(sc, with_list)
        a._glass_bg = lambda: behind
        a._apply_scale()
        a._set_art(cover if view["cover"] else None)
        title, artist, album = SONGS[view["song"]]
        song = {"title": title, "artist": artist, "album": album, "shuffle": view["shuffle"], "repeat": view["repeat"]}
        a.st = dict(song, ok=True) if view["track"] == "live" else {"ok": False}
        a.last = song if view["track"] == "offline" else None
        a.pending = None
        a.web = self.ns(connected=True, has_library=view["can_like"], liked_state=lambda t: view["liked"], offline=False)
        a._playing = lambda: view["playing"]
        a._sleep_minutes = lambda: view["sleep"]
        a._vol_shown = lambda: view["volume"]
        a.hover, a.pressed, a.play_r = view["hover"], view["pressed"], view["play_r"]
        a.drag_seek = None
        self.strip_args = strip

    def base(self):
        return self.a._render_base(True, [], None)

    def strip(self, base):
        a, t = self.a, self.strip_args
        a.base_strip = base.crop((0, a.sy0, a.WP, a.sy0 + a.sh))
        a.amp, a.phase, hover = t["amp"], t["phase"], a.hover
        a.hover = "seek" if t["active"] else None
        out = a._render_strip(t["frac"], t["shown"], t["end"])
        a.hover = hover
        return out


def wallpaper(rnd, w, h):
    return abstract_cover(rnd, 260, 0).resize((w, h)).filter(ImageFilter.GaussianBlur(9))


@part
def widget(px):
    """The normal widget: card with everything on it, and the progress strip."""
    rnd, app, out = random.Random(8), WidgetApp(), []
    covers = [abstract_cover(rnd, 300, 6) for _ in range(4)]
    cover_at = [px.add(c) for c in covers]
    behind = {}
    for i, (name, look, view, strip) in enumerate(widget_states()):
        sc = look["scale"]
        size = canvas(sc)
        if sc not in behind:
            img = wallpaper(rnd, *size)
            behind[sc] = img, px.add(img)
        app.set(look, view, strip, covers[i % 4], behind[sc][0])
        base, hits = app.base()
        out.append({"name": name, "look": look, "view": view, "strip": strip, "song": SONGS[view["song"]],
                    "cover": cover_at[i % 4], "behind": behind[sc][1], "size": size, "hits": hits, "strip_y": app.a.sy0,
                    "seed": app.a.seed, "out": px.add(base), "out_strip": px.add(app.strip(base))})
    app.a.root.destroy()
    return out


def sheet(folder):
    """target/parity/sheet.png: Python, Rust and their difference (x16) for the states the example
    'render' wrote to folder; and how long Python takes to draw them."""
    with open(os.path.join(OUT, "widget.json"), encoding="utf-8") as f:
        cases = json.load(f)
    with open(os.path.join(OUT, "widget.bin"), "rb") as f:
        data = f.read()

    def stored(v, mode="RGBA"):
        return Image.frombytes(mode, (v["w"], v["h"]), data[v["at"]:v["at"] + v["w"] * v["h"] * v["n"]])
    app, times, rows, worst = WidgetApp(), [], [], 0
    for name in sorted(os.listdir(folder), key=lambda n: int(n.split(".")[0])):
        c = cases[int(name.split(".")[0])]
        python = stored(c["out"])
        python.paste(stored(c["out_strip"]), (0, c["strip_y"]))
        with open(os.path.join(folder, name), "rb") as f:
            rust = Image.frombytes("RGBA", python.size, f.read())
        diff = ImageChops.difference(python, rust)
        worst = max([worst] + [hi for _lo, hi in diff.getextrema()])
        rows.append((python, rust, diff.convert("RGB").point(lambda v: min(255, v * 16))))
        app.set(c["look"], c["view"], c["strip"], stored(c["cover"], "RGB"), stored(c["behind"], "RGB"))
        for _ in range(12):
            t0 = time.perf_counter()
            base, _hits = app.base()
            base.paste(app.strip(base), (0, app.a.sy0))
            times.append(time.perf_counter() - t0)
    app.a.root.destroy()
    w, h = rows[0][0].size
    out = Image.new("RGB", (3 * (w + 12) + 12, len(rows) * (h + 6) + 40), (92, 98, 110))
    d, font = ImageDraw.Draw(out), ImageFont.truetype("segoeui.ttf", 18)
    for i, title in enumerate(("Python 1.4.1", "Rust", "Difference x16")):
        d.text((14 + i * (w + 12), 8), title, font=font, fill="white")
    for y, row in enumerate(rows):
        for x, img in enumerate(row):
            out.paste(img, (12 + x * (w + 12), 40 + y * (h + 6)), img if img.mode == "RGBA" else None)
    path = os.path.join(ROOT, "rust", "target", "parity", "sheet.png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    out.save(path)
    print(f"Python: {sorted(times)[len(times) // 2] * 1000:.2f} ms for a full redraw (median)")
    print(f"{len(rows)} states, largest difference {worst}: {path}")


ON_LIST_SHEET = {"list_card": ("queue", "recent", "lists", "line 3", "connect", "shadcn light=False solid", "neu light=True lyrics"),
                 "stats_card": ("period 7", "period all", "neu light=False solid", "shadcn light=True hours")}


def lists(folder):
    """target/parity/lists.png: the five tabs, Python left, Rust right, from the pictures
    'COVERGLOW_SHEET=<folder> cargo test --test widget' wrote."""
    pairs = []
    for name, chosen in ON_LIST_SHEET.items():
        with open(os.path.join(OUT, name + ".json"), encoding="utf-8") as f:
            cases = {c["name"]: c["out"] for c in json.load(f)}
        with open(os.path.join(OUT, name + ".bin"), "rb") as f:
            data = f.read()
        for n in chosen:
            v = cases[n]
            with open(os.path.join(folder, f"{name} {n}.rgba"), "rb") as f:
                pairs.append([Image.frombytes("RGBA", (v["w"], v["h"]), d)
                              for d in (data[v["at"]:v["at"] + v["w"] * v["h"] * v["n"]], f.read())])
    columns = 3
    w, h = (max(p[0].size[i] for p in pairs) + 12 for i in (0, 1))
    out = Image.new("RGB", (columns * (2 * w + 20), -(-len(pairs) // columns) * h + 12), (92, 98, 110))
    for i, pair in enumerate(pairs):
        for j, img in enumerate(pair):
            out.paste(img, (i % columns * (2 * w + 20) + j * w + 12, i // columns * h + 12), img)
    path = os.path.join(ROOT, "rust", "target", "parity", "lists.png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    out.save(path)
    print(path)


@part
def motion(px):
    """Music level, wave, play button and window fade over many made-up frames."""
    import inspect
    from types import SimpleNamespace
    rnd, now, out = random.Random(9), 100.0, []
    vol = SimpleNamespace(value=0.0, peak=lambda names: vol.value, get=lambda: None)
    a = SimpleNamespace(cfg={"react": True, "wave": True, "duck": False, "fps": 60}, volume=vol, level=0.0, mini=False,
                        _lvl_lo=None, _lvl_hi=None, _vol_pending=None, _duck=None, _duck_fade=None, sleep_fade=None,
                        _alarm_fade=None, play_r=18.0, amp=0.0, phase=0.0)
    # the animation part of _tick_body, as it is in the app
    src = inspect.getsource(s.App._tick_body)
    src = src[src.index("        # play button shape morph"):src.index("        self._render_all()\n")]
    code = compile("animating = False\n" + inspect.cleandoc(src), "tick", "exec")
    for i in range(600):
        dt = rnd.choice((0.015625, 0.015625, 0.031, 0.2, 0.09))
        now += dt
        playing = (i // 70) % 3 != 2
        a.cfg["react"], a.cfg["wave"] = (i // 150) % 2 == 0, (i // 200) != 1
        vol.value = 0.0 if rnd.random() < 0.05 else rnd.uniform(0.3, 0.9)
        s.App._audio_tick(a, now, {"ok": True}, playing)
        env = {"self": a, "playing": playing, "dt": dt, "AMP": s.AMP, "LAM": s.LAM}
        exec(code, env)
        out.append({"dt": dt, "now": now, "playing": playing, "react": a.cfg["react"], "wave": a.cfg["wave"], "peak": vol.value,
                    "level": a.level, "amp": a.amp, "phase": a.phase, "play_r": a.play_r, "moving": env["animating"]})
    fades = []
    for ms in (s.FRAME_MS, 2 * s.FRAME_MS):
        for cur in range(0, 256, 5):
            for target in (0, 60, 153, 255):
                w = SimpleNamespace(_alpha_job=None, _target_alpha=lambda: target, frame_ms=lambda: ms, _alpha_step=None,
                                    surface=SimpleNamespace(alpha=cur, _commit=lambda r: None),
                                    root=SimpleNamespace(after=lambda ms, f: None))
                s.App._alpha_step(w)
                fades.append([cur, target, ms, w.surface.alpha])
    targets = []
    for opacity in (100, 85, 33):
        for idle in (60, 95, 25):
            for hover in (True, False):
                for inside in (True, False):
                    w = SimpleNamespace(cfg={"opacity": opacity, "idle_opacity": idle, "hover_opaque": hover}, inside=inside)
                    targets.append([opacity, idle, hover, inside, s.App._target_alpha(w)])
    return {"frames": out, "fades": fades, "targets": targets}


@part
def transition(px):
    """Cross-fades between two pictures of the widget, and the bytes a window gets."""
    from types import SimpleNamespace
    rnd, out, clock = random.Random(10), [], s.time.monotonic
    w, wide = 120, 128   # the card and the whole window
    for old_h, new_h in ((90, 90), (90, 40), (40, 90)):
        a_img, b_img = noise(rnd, wide, 96, "RGBA"), noise(rnd, wide, 96, "RGBA")
        at = px.add(a_img), px.add(b_img)
        for bottom in (False, True):
            for r0, r1, ui in ((28, 28, "material"), (28, 16, "neu"), (28, 16, "shadcn")):
                s.set_style(ui, 1)
                mini = [r0 == 16, r1 == 16]
                a = SimpleNamespace(_morph=None, _frame=a_img, _shown_h=old_h, mini=mini[0], S=1, WMAX=wide, WP=w, base_key=None,
                                    _anchor={"bottom": bottom, "deferred": None}, MORPH_S=0.26, _morph_step=lambda: None,
                                    _take_move=lambda: None, _finish_morph=lambda: None)
                shown = []
                a.surface = SimpleNamespace(full=lambda img, h, pos=None: shown.append(img))

                def change():
                    a.mini = mini[1]

                def render():
                    a._frame, a._shown_h = b_img, new_h
                a._render_all = render
                s.time.monotonic = lambda: 50.0
                old_mini_h, s.MINI_H = s.MINI_H, 32   # radius 16 in mini mode
                s.App._transition(a, change, dur=0.35)
                s.MINI_H = old_mini_h
                for t in (0.0, 0.03, 0.1, 0.22, 0.4):
                    s.time.monotonic = lambda: 50.0 + t
                    s.App._morph_step(a)
                    img = shown.pop()
                    out.append({"ui": ui, "old": at[0], "new": at[1], "heights": [old_h, new_h], "w": w, "bottom": bottom,
                                "radii": [a._morph["r0"], a._morph["r1"]], "t": t, "out": px.add(img),
                                "bgra": px.add(s.LayeredSurface.to_bgra(img), img.size, 4)})
    s.time.monotonic = clock
    return out


@part
def glass(px):
    """The blurred wallpaper behind the widget, for a stretched and a filling wallpaper."""
    from types import SimpleNamespace
    rnd, out = random.Random(11), []
    path = os.path.join(TMP, "wallpaper.png")
    real = s.winreg, s.monitor_info
    for size in ((800, 600), (1280, 400), (300, 900)):
        img = abstract_cover(rnd, 300, 0).resize(size)
        img.save(path)
        at = px.add(img)
        for mon in ((0, 0, 1920, 1080), (-1080, 200, 0, 2120)):
            for style in ("10", "2"):
                class Key:
                    def __enter__(self):
                        return self

                    def __exit__(self, *a):
                        return False
                s.winreg = SimpleNamespace(OpenKey=lambda *a: Key(), HKEY_CURRENT_USER=0, QueryValueEx=lambda k, n: (style, 1))
                rect = SimpleNamespace(left=mon[0], top=mon[1], right=mon[2], bottom=mon[3])
                s.monitor_info = lambda h: SimpleNamespace(rcMonitor=rect)
                x, y, w, h = mon[0] + 333, mon[1] + 77, 230, 170
                a = SimpleNamespace(_glass={}, _win_pos=lambda: (x, y), hwnd=0, WMAX=w, HMAX=h, _wallpaper_file=lambda: (path, 1))
                got = s.App._glass_bg(a)
                out.append({"src": at, "monitor": mon, "stretch": style == "2", "area": [x, y, x + w, y + h], "out": px.add(got)})
    s.winreg, s.monitor_info = real
    return out


@part
def picture(px):
    """Picture files as covers come, and what Pillow reads from them."""
    rnd, out = random.Random(12), []
    base = abstract_cover(rnd, 160, 3)
    wide = abstract_cover(rnd, 200, 0).resize((203, 77))
    clear = base.convert("RGBA")
    clear.putalpha(Image.linear_gradient("L").resize(clear.size))
    for name, img, args in (("jpeg 95", base, {"format": "JPEG", "quality": 95, "subsampling": 0}),
                            ("jpeg 75", wide, {"format": "JPEG", "quality": 75}),
                            ("jpeg progressive", base, {"format": "JPEG", "quality": 85, "progressive": True}),
                            ("jpeg grey", base.convert("L"), {"format": "JPEG", "quality": 90}),
                            ("png", wide, {"format": "PNG"}), ("png alpha", clear, {"format": "PNG"}),
                            ("png grey", wide.convert("L"), {"format": "PNG"}),
                            ("png palette", wide.quantize(40), {"format": "PNG"}), ("bmp", wide, {"format": "BMP"})):
        path = os.path.join(TMP, "picture")
        img.save(path, **args)
        with open(path, "rb") as f:
            data = f.read()
        out.append({"name": name, "file": px.add(data, (len(data), 1), 1), "out": px.add(Image.open(path).convert("RGB"))})
    return out


@part
def links(px):
    """Search links for titles with every kind of character."""
    from types import SimpleNamespace
    out, seen, real = [], [], s.open_spotify
    s.open_spotify = lambda uri=None, web=None: seen.append((uri, web))
    for q in ("Golden Hour Drive The Paper Moons", "AC/DC", "50% & more?", "夜明けのうた", "Şebnem Ferah ~_.-", "a+b=c #1 'x'"):
        s.App._spotify_search(q)
        out.append([q, *seen.pop()])
    s.open_spotify = real
    return out


@part
def defaults(px):
    """The settings App.__init__ starts with (lang depends on Windows)."""
    import ast
    import inspect
    import textwrap
    tree, out = ast.parse(textwrap.dedent(inspect.getsource(s.App.__init__))), {}
    for n in ast.walk(tree):
        if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and n.func.attr == "setdefault":
            key = ast.literal_eval(n.args[0])
            if key != "lang":
                out[key] = ast.literal_eval(n.args[1])
    return out


@part
def mini(px):
    """Mini mode: the pill, its progress line and the scrolling title."""
    rnd, app, out, clock = random.Random(13), WidgetApp(), [], s.time.monotonic
    cover = abstract_cover(rnd, 200, 4)
    cover_at = px.add(cover)
    views = {"playing": {}, "paused": {"playing": False, "play_r": 16.0}, "no track": {"track": "none", "playing": False},
             "offline": {"track": "offline", "playing": False}, "offline long": {"track": "offline", "playing": False, "song": "long"},
             "no cover": {"cover": False}, "no cover hover": {"cover": False, "hover": "art"}, "sleep": {"sleep": 25},
             "sleep title only": {"sleep": 5, "song": "title only"}, "morphing": {"play_r": 21.3, "pressed": "play"}}
    views |= {f"song {n}": {"song": n} for n in SONGS}
    views |= {f"hover {h}": {"hover": h} for h in ("art", "prev", "play", "next", "open")}
    views |= {f"volume {v}": {"volume": v, "hover": "art"} for v in (0, 45, 100)}
    fracs = (0.0, 0.004, 0.4, 1.0)
    states = [(f"{ui}: {n}", {"ui": ui}, v) for ui in ("material", "shadcn", "neu") for n, v in views.items()]
    states += [(f"{ui}: light={light} {bg} x{sc}", {"ui": ui, "light": light, "bg": bg, "scale": sc}, {"song": song})
               for ui in ("material", "shadcn", "neu") for light in (False, True) for bg in ("solid", "glass", "clear")
               for sc, song in ((1, "plain"), (1.5, "long"))]
    states += [("Turkish", {"lang": "tr"}, {"track": "offline", "playing": False}), ("small", {"scale": 0.6}, {"song": "long"})]
    for i, (name, look, view) in enumerate(states):
        look, view = LOOK | look | {"mini": True}, VIEW | view
        sc = look["scale"]
        size = round((s.W + 8) * sc), round((s.MINI_H + 8) * sc)
        behind = wallpaper(rnd, *size)
        strip = STRIP | {"frac": fracs[i % 4]}
        s.time.monotonic = lambda: 100.0
        app.set(look, view, strip, cover, behind)
        a = app.a
        a.WMAX, a.HMAX = size
        base, hits = a._render_mini()
        a.base = base
        scroll = []
        if a.marq:
            for t in (0.0, 1.9, 2.4, 5.0, 9.7, 31.3):
                s.time.monotonic = lambda: 100.0 + t
                off = a._marq_offset()
                scroll.append([t, off, a.marq["x"], a.marq["y0"], px.add(a._render_marquee(off))])
        out.append({"name": name, "look": look, "view": view, "strip": strip, "song": SONGS[view["song"]], "cover": cover_at,
                    "behind": px.add(behind), "size": size, "hits": hits, "strip_y": a.sy0, "seed": a.seed, "scroll": scroll,
                    "out": px.add(base), "out_strip": px.add(app.strip(base))})
    s.time.monotonic = clock
    app.a.root.destroy()
    return out


@part
def menu(px):
    """Every page of the right-click menu."""
    from types import SimpleNamespace
    s.APP_VERSION = "2.0.0"
    rnd, app, out, clock = random.Random(14), WidgetApp(), [], s.time.monotonic
    a, pages = app.a, ("main", "look", "widget", "notif", "keys", "duck", "sleep", "alarm", "lang", "share")
    start = [None]   # None: a dev build, where the row is greyed out
    a._startup_on = lambda: bool(start[0])
    a._duck_choices = lambda: ["discord.exe", "game.exe", "zoom.exe"]
    work_area = s.MenuPanel._work_area
    real_items, behind = s.MenuPanel.items, {}
    base = {"mode": "desktop", "opacity": 100, "wave": True, "locked": False, "hover_opaque": True, "idle_opacity": 60,
            "hotkeys": False, "notify": True, "toast_pos": "br", "toast_secs": 3.5, "toast_open": True, "fps": 60,
            "memory": True, "react": True, "duck": False, "osd": True, "duck_apps": ["discord.exe"], "duck_level": 30,
            "alarm": {"on": False, "time": "08:00"}, "show_queue": False, "queue_rows": 3, "startup": False}
    other = {"mode": "top", "opacity": 80, "wave": False, "locked": True, "hover_opaque": False, "idle_opacity": 30,
             "hotkeys": True, "notify": False, "toast_pos": "tl", "toast_secs": 10, "toast_open": False, "fps": 30,
             "react": False, "duck": True, "osd": False, "duck_apps": ["zoom.exe", "game.exe"], "duck_level": 50,
             "alarm": {"on": True, "time": "06:45"}}

    def items(self):
        rows = real_items(self)
        for r in rows:
            if r.get("id") == "t_start" and start[0] is None:
                r["disabled"] = True
        return rows
    s.MenuPanel.items = items

    def add(page, look=None, cfg=None, hover=None, scroll=0.0, mini=False, sleep=None, choice=0, slide=None,
            at=(500, 200), area=(0, 0, 1920, 1040), before=(), connected=False, devices=None, imported=False,
            startup=None, update=None):
        start[0], a.update_tag = startup, update
        look = LOOK | (look or {}) | {"mini": mini}
        dpi = look.get("dpi", 1)
        look = dict(look, scale=round(0.85 * dpi, 4))
        settings = base | (cfg or {})
        app.set(look, VIEW | {"sleep": sleep}, STRIP, None, wallpaper(rnd, 40, 40).resize((700, 500)))
        a.cfg.update(settings, scale=0.85)
        a.dpi, a.WMAX, a.HMAX = dpi, 700, 500
        a.web.connected, a.web.disconnect, a.imported = connected, None, {"2025-01-01": {}} if imported else {}
        a.sleep_end, a.sleep_choice, a.pal_to = 1.0 if sleep else None, choice, a.pal
        a._render_mini() if mini else a._render_base(True, [], None)   # sets the card's STYLE flags
        m = object.__new__(s.MenuPanel)
        m._jobs, m.app, m.S, m._closing, m._ifonts = set(), a, dpi, False, {}
        m._font_spec = {k: (n, p, n == "seguisb.ttf") for k, (n, p) in {
            "label": ("segoeui.ttf", 13), "value": ("segoeui.ttf", 12), "head": ("seguisb.ttf", 11), "title": ("seguisb.ttf", 15),
            "seg": ("segoeui.ttf", 12), "segb": ("seguisb.ttf", 12), "tiny": ("segoeui.ttf", 10)}.items()}
        m.F = {k: s.TextFont(n, p, dpi, bold=b) for k, (n, p, b) in m._font_spec.items()}
        m.pages = ["main"] if page == "main" else ["main", page]
        m.scroll, m.hover, m.hits, m.devices, m.anchor = 0.0, None, [], devices, at
        wa = SimpleNamespace(left=area[0], top=area[1], right=area[2], bottom=area[3])
        s.MenuPanel._work_area = staticmethod(lambda x, y: wa)
        m.max_h = (wa.bottom - wa.top) / dpi - 2 * m.M - 8
        m.WM, m.HM = round((m.PW + 2 * m.M) * dpi), round((m.max_h + 2 * m.M) * dpi) + 2
        shown = []
        m.surface = SimpleNamespace(full=lambda img, h=None, pos=None: shown.append((img, pos)))
        m._after = lambda ms, fn: 1
        size = (m.WM, m.HM)
        if look["bg"] == "glass" and size not in behind:
            img = wallpaper(rnd, *size)
            behind[size] = img, px.add(img)
        a._glass_at = lambda x, y, w, h: behind[size][0]
        now = 1000.0
        s.time.monotonic = lambda: now
        first = True
        for earlier in before:   # pages shown before this one: they decide where it opens
            m.pages = ["main", earlier] if earlier != "main" else ["main"]
            m.render(place=first)
            first = False
        m.pages = ["main"] if page == "main" else ["main", page]
        if slide:   # another choice was made `slide` seconds ago
            m.render(place=first)
            first = False
            key, value, now0 = slide
            a.cfg[key] = settings[key] = value
            m.render()
            now += now0
        m.scroll, m.hover = scroll, hover
        m.render(place=first)
        img, pos = shown[-1]
        rows = [[it["t"], it.get("label", ""), it.get("value") if isinstance(it.get("value"), str) and it["t"] in ("nav", "action", "info", "radio")
                 else "", it.get("on"), bool(it.get("disabled"))] for it in m.items()]
        h = round((m.vh + 2 * m.M) * dpi)
        out.append({"page": page, "look": look, "dpi": dpi, "cfg": {k: v for k, v in dict(a.cfg).items() if k in base or k in
                    ("ui", "theme", "accent", "bg", "scale")}, "seed": a.seed, "hover": hover, "scroll": scroll, "mini": mini, "sleep": sleep,
                    "choice": choice, "connected": connected, "devices": devices, "imported": imported, "startup": startup, "update": update, "at": at, "area": area, "before": before, "slide": slide, "first": base | (cfg or {}),
                    "behind": behind[size][1] if look["bg"] == "glass" else None, "rows": rows, "pos": pos, "vh": m.vh,
                    "hits": [h_[:5] for h_ in m.hits], "out": px.add(img.crop((0, 0, m.WM, h)))})
    for ui in ("material", "shadcn", "neu"):
        for light in (False, True):
            for page in pages:
                add(page, {"ui": ui, "light": light}, other if light else None, sleep=25 if light else None, choice=30 if light else 0)
            for page in ("main", "look"):
                add(page, {"ui": ui, "light": light, "bg": "glass"})
            add("look", {"ui": ui, "light": light, "bg": "clear", "dpi": 1.5}, {"opacity": 70})
            add("notif", {"ui": ui, "light": light, "bg": "glass", "dpi": 1.25}, other)
        for page, hover in (("main", "q_mini"), ("main", "p_look"), ("main", "a_close"), ("main", "p_dev"), ("look", "back"), ("look", "s_theme:2"),
                            ("look", "s_theme:0"), ("look", "s_acc:3"), ("widget", "t_wave"), ("sleep", "r_sl45"), ("look", "s_idle:1")):
            add(page, {"ui": ui}, {"hover_opaque": False} if hover == "s_idle:1" else None, hover)
        for t in (0.0, 0.05, 0.2, 0.35, 0.5):
            add("look", {"ui": ui}, {"idle_opacity": 80}, slide=("idle_opacity", 30, t))
        add("look", {"ui": ui}, scroll=130.0, area=(0, 0, 1000, 480), at=(300, 100))
        for light, found in ((False, True), (True, True), (False, False)):
            look = {"ui": ui, "light": light, "lang": "tr" if light else "en"}
            add("account", look, connected=found, imported=light, hover="a_disc" if light else None)
            add("main", look, connected=found)
            add("main", look, update="v2.1.0", hover="a_upd" if light else None)
            add("widget", look, startup=light)
            tv = {"id": "b", "name": "Oturma Odası TV \u30c6\u30ec\u30d3 with a name that is far too long", "type": "TV", "active": light}
            for devices in ([{"id": "a", "name": "PC", "type": "Computer", "active": True}, tv] if found else [], None, "need", "err"):
                add("devices", look, connected=devices != "need", devices=devices, hover="r_dev1" if devices and light else None)
    add("main", {"accent": "blue"}, mini=True)
    for page in pages:
        add(page, {"lang": "tr", "accent": "purple"}, other, sleep=7, choice=15)
    # corners, another monitor, pages of other heights after the first
    for at, area in (((1900, 1030), (0, 0, 1920, 1040)), ((3, 1030), (0, 0, 1920, 1040)), ((-1900, 5), (-1920, 0, 0, 1040)),
                     ((-10, 900), (-1920, -200, 0, 880)), ((700, 700), (0, 40, 1920, 1080))):
        for before in ((), ("main",), ("main", "look"), ("look",)):
            add("lang" if before else "main", at=at, area=area, before=before)
    s.MenuPanel.items, s.MenuPanel._work_area, s.time.monotonic = real_items, work_area, clock
    a.root.destroy()
    return out


@part
def toast(px):
    """Track toasts and short messages."""
    from types import SimpleNamespace
    rnd, app, out = random.Random(15), WidgetApp(), []
    a, cover = app.a, abstract_cover(rnd, 200, 4)
    cover_at = px.add(cover)
    behind = wallpaper(rnd, 500, 400)
    icons = {"play": s.IC_PLAY, "volume": s.IC_VOL, "alarm": s.IC_ALARM}
    messages = [("play", "Play · Golden Hour Drive", None, None), ("volume", "Volume", 0.45, None), ("volume", "Volume", 0.0, None),
                ("volume", "Volume", 1.0, None), ("alarm", "Your settings could not be read", None, "Changes are not saved this time, sorry"),
                ("alarm", "A message that is far too long for the little space there is", None, None)]
    for ui in ("material", "shadcn", "neu"):
        for light, bg, sc in ((False, "solid", 1), (True, "solid", 1.5), (True, "glass", 1), (False, "clear", 0.6)):
            for with_cover in (True, False):
                look = LOOK | {"ui": ui, "light": light, "bg": bg, "scale": sc}
                app.set(look, VIEW | {"cover": with_cover}, STRIP, cover, behind)
                a._render_base(True, [], None)
                a.pal_to = a.pal
                t = object.__new__(s.Toast)
                t.app, t.WM, t.HM = a, round(t.TW * sc * s.SCALE_MAX), round(t.TH * sc * s.SCALE_MAX)
                case = {"look": look, "cover": cover_at if with_cover else None, "size": [t.WM, t.HM], "seed": a.seed}
                for name in ("plain", "long", "japanese", "unnamed", "title only") if with_cover else ("plain",):
                    title, artist, _album = SONGS[name]
                    out.append({**case, "song": [title, artist], "out": px.add(t._render({"title": title, "artist": artist}))})
                shown = []
                t._present = lambda img, w, h, fs, hold: shown.append((img, w, h))
                for icon, text, value, sub in messages if with_cover else ():
                    t.show_message(icons[icon], text, value=value, sub=sub)
                    out.append({**case, "icon": icons[icon], "text": text, "value": value, "sub": sub, "out": px.add(shown.pop()[0])})
    a.root.destroy()
    return out


@part
def sound(px):
    """Ducking, sleep timer and alarm: what they do to the volume over many made-up ticks."""
    from types import MethodType, SimpleNamespace
    out, clock, local = [], s.time.monotonic, s.time.localtime
    for run in range(8):
        rnd, now, jobs, frames = random.Random(20 + run), [500.0], [], []
        vol = SimpleNamespace(v=rnd.choice((0.8, 0.55, 0.03)), talk=0.0, there=True)
        vol.get = lambda: vol.v if vol.there else None
        vol.peak = lambda names: vol.talk if "discord.exe" in names else 0.0

        def put(v):
            vol.v = max(0.0, min(1.0, v))
            return vol.v
        vol.set = put
        sent = []
        cfg = type("C", (dict,), {"save": lambda self: None})(
            react=False, wave=False, duck=True, duck_apps=["discord.exe"], duck_level=rnd.choice((30, 10, 70)),
            alarm={"on": run % 2 == 1, "time": "08:00"})
        a = SimpleNamespace(cfg=cfg, volume=vol, st={}, level=0.0, mini=False, _lvl_lo=None, _vol_pending=None, _duck=None,
                            _duck_fade=None, sleep_fade=None, sleep_end=None, sleep_choice=0, _alarm_fade=None, _alarm_day=None,
                            hwnd=0, vol_val=None, vol_until=0, base_key=None,
                            media=SimpleNamespace(command=lambda c, arg=None: sent.append(c)),
                            root=SimpleNamespace(after=lambda ms, f: jobs.append((now[0] + ms / 1000, f))),
                            toast=SimpleNamespace(hwnd=0, show_message=lambda *x, **k: sent.append("message")))
        for name in ("_audio_tick", "_duck_restore", "_vol_mark", "_change_volume", "_set_sleep", "_restore_sleep_volume",
                     "_sleep_tick", "_finish_sleep", "_sleep_minutes", "_alarm_tick"):
            setattr(a, name, MethodType(getattr(s.App, name), a))
        old = s.open_spotify, s.fullscreen_app
        s.open_spotify, s.fullscreen_app = lambda *x: sent.append("open"), lambda own=(): None
        s.time.monotonic = lambda: now[0]
        start = local(1750000000)
        minute = [7 * 60 + 58.0]
        s.time.localtime = lambda *x: s.time.struct_time((2025, 6, 15, int(minute[0]) // 60 % 24, int(minute[0]) % 60, 0, 6,
                                                          166 + int(minute[0]) // 1440, 0))
        ok, playing, talking = run != 3, run != 5, False
        for i in range(700):
            dt = rnd.choice((0.0156, 0.05, 0.2, 0.45))
            now[0] += dt
            minute[0] += dt / 60 * (30 if run % 2 else 0)
            if rnd.random() < 0.03:
                talking = not talking
            vol.talk = rnd.uniform(0.02, 0.6) if talking else rnd.uniform(0, 0.01)
            if run % 2 and minute[0] < 481:
                vol.talk = 0.0   # the alarm while lowered: Rust goes to the real volume, Python to the lowered one
            if rnd.random() < 0.01:
                playing = not playing
            if run == 3 and i == 300:
                ok = True   # Spotify opened after the alarm
            vol.there = ok and not 400 < i < 410
            do = None
            if rnd.random() < 0.015:
                do = ["volume", rnd.choice((0.05, -0.05))]
                a._change_volume(do[1])
            elif run in (2, 4, 6) and i in (100, 330, 520):
                do = ["sleep", {100: 1 / 6, 330: 0.5, 520: 0}[i]]   # minutes, shortened
                a._set_sleep(do[1])
            for job in [j for j in jobs if j[0] <= now[0]]:
                jobs.remove(job)
                job[1]()
            st = {"ok": ok, "playing": playing, "title": "S"}
            a.st = st
            sent.clear()
            a._audio_tick(now[0], st, playing and ok)
            a._alarm_tick(st)
            a._sleep_tick(now[0], playing and ok)
            if "pause" in sent:
                playing = False
            if "play" in sent:
                playing = True
            frames.append({"now": now[0], "ok": ok, "playing": st["playing"], "talk": vol.talk, "there": vol.there, "do": do,
                           "clock": [s.time.strftime("%H:%M", s.time.localtime()), s.time.localtime().tm_yday],
                           "volume": vol.v, "sent": list(sent), "mark": cfg.get("vol_restore"), "minutes": a._sleep_minutes()})
        s.open_spotify, s.fullscreen_app = old
        out.append({"cfg": {k: v for k, v in cfg.items() if k != "vol_restore"}, "first": frames[0]["volume"], "frames": frames,
                    "start": rnd and None})
    s.time.monotonic, s.time.localtime = clock, local
    return out


@part
def share(px):
    """The share card."""
    from types import SimpleNamespace
    rnd, app, out = random.Random(16), WidgetApp(), []
    a, cover = app.a, abstract_cover(rnd, 300, 4)
    cover_at, shown, real, home = px.add(cover), [], s.copy_image_to_clipboard, os.environ["USERPROFILE"]
    s.copy_image_to_clipboard = lambda img: shown.append(img)
    os.environ["USERPROFILE"] = TMP
    a.toast = SimpleNamespace(show_message=lambda *x, **k: None)
    for ui in ("material", "shadcn", "neu"):
        for light, song, with_cover, lang in ((False, "plain", True, "en"), (True, "long", True, "tr"), (False, "japanese", False, "en"),
                                              (True, "title only", False, "en")):
            look = LOOK | {"ui": ui, "light": light, "lang": lang, "scale": 0.85}
            app.set(look, VIEW | {"song": song, "cover": with_cover}, STRIP, cover, None)
            a._render_base(True, [], None)
            a._share_card()
            out.append({"look": look, "song": SONGS[song], "cover": cover_at if with_cover else None, "out": px.add(shown.pop())})
    s.copy_image_to_clipboard, os.environ["USERPROFILE"] = real, home
    a.root.destroy()
    return out


LINES = [(1.0, "Bir yağmur başlar"), (4.5, "Rain on the window, and the long road home goes on and on and on"), (9.0, ""),
         (12.0, "夜明けのうた"), (15.0, "I hear the tide 🌊"), (20.5, "So hold the line"), (30.0, "Sonra güneş doğar"), (44.0, "The end")]
ROWS = [("Tidal Lines", "Nova Harbor", 214, 0), ("Şarkıların Sonuna Kadar Uzanan Çok Uzun Bir Ad", "Çeşitli Sanatçılar, İnci & Gökçe", 3725, 1),
        ("夜明けのうた そして続く長い物語のはじまり", "星野", 61, None), ("🔥 Fuego", "", 0, 2), ("Ad", "A", 9, "cal")]


def list_states():
    """(name, look, list) of every picture; list: what the card below shows."""
    ls = {"tab": "queue", "collapsed": False, "rows": 3, "kind": "rows", "n": 3, "hover": None}
    kinds = {"queue": {}, "recent": {"tab": "recent"}, "lists": {"tab": "lists"}, "recent, 5": {"tab": "recent", "rows": 5, "n": 5}}
    kinds |= {f"{n} of 5": {"rows": 5, "n": n} for n in (1, 2, 5)}
    kinds |= {f"hover tab {t}": {"hover": f"tab_{t}"} for t in ("queue", "recent", "lists", "lyrics", "stats")}
    kinds |= {"hover row": {"hover": "q1"}, "hover last": {"tab": "recent", "rows": 5, "n": 5, "hover": "h4"},
              "hover collapse": {"hover": "qcollapse"}, "hover playlist": {"tab": "lists", "hover": "pl0"}}
    kinds |= {f"collapsed {t}": {"tab": t, "collapsed": True} for t in ("queue", "lyrics", "stats")}
    kinds |= {f"text {k}": {"kind": "text", "text": k} for k in ("loading", "queue_empty", "offline", "recent_empty", "pl_err", "pl_empty")}
    kinds |= {"connect": {"kind": "connect"}, "connect hover": {"kind": "connect", "hover": "connect"},
              "connect lists": {"kind": "connect", "tab": "lists"}, "again": {"kind": "connect", "tab": "lists", "again": True}}
    kinds |= {"saved queue": {"note": True}, "saved lists": {"note": True, "tab": "lists", "n": 2}}
    kinds |= {f"scroll {at} of {n}": {"tab": "recent", "rows": r, "n": r, "scroll": [at, n]}
              for at, n, r in ((0, 5, 3), (1, 5, 3), (2, 5, 3), (10, 50, 5), (45, 50, 5), (0, 3, 3))}
    ly = {"tab": "lyrics", "kind": "lyrics", "synced": True, "lines": 8, "cur": 3, "off": 0, "msg": None}
    kinds |= {f"line {c}": ly | {"cur": c, "rows": r} for c, r in ((-1, 3), (0, 3), (2, 4), (3, 5), (7, 3), (7, 5))}
    kinds |= {"plain": ly | {"synced": False, "cur": -1}, "plain, 5": ly | {"synced": False, "cur": -1, "rows": 5},
              "short": ly | {"lines": 2, "cur": 1}, "one row": ly | {"rows": 1}, "no lines": ly | {"lines": 0, "cur": -1}}
    kinds |= {f"timing {o}": ly | {"off": o} for o in (0.25, -1.5, 1, 30, -30)}
    kinds |= {f"hover {h}": ly | {"hover": h} for h in ("ly2", "ly3", "lo-", "lo0", "lo+")}
    kinds |= {f"lyrics {m}": ly | {"msg": m} for m in ("ly_loading", "ly_none", "ly_instr", "ly_err", "offline", "waiting_title")}
    out = []

    def add(name, look, lst):
        out.append((name, LOOK | look, ls | lst))
    for name, lst in kinds.items():
        add(name, {}, lst)
    for ui in ("material", "shadcn", "neu"):
        for light in (False, True):
            look = {"ui": ui, "light": light}
            for bg in ("solid", "glass", "clear"):
                add(f"{ui} light={light} {bg}", look | {"bg": bg}, {"hover": "q1", "tab": "queue"})
            add(f"{ui} light={light} lyrics", look, ly | {"hover": "ly3"})
            add(f"{ui} light={light} connect", look, {"kind": "connect"})
            for sc in (0.6, 1.5, 1.8):
                add(f"{ui} light={light} x{sc}", look | {"scale": sc}, {"tab": "recent", "rows": 5, "n": 5, "scroll": [3, 9]})
                add(f"{ui} light={light} lyrics x{sc}", look | {"scale": sc}, ly | {"off": 0.25, "rows": 4})
        for name in ("queue", "lists", "connect", "again", "text pl_err", "saved queue", "plain", "timing 0.25", "timing 0", "lyrics ly_err"):
            add(f"{ui} Turkish {name}", {"ui": ui, "lang": "tr"}, kinds.get(name, ly))
    return out


def show_list(app, lst, covers):
    """Give the App the data that makes it draw this list; returns the texts as the Rust view gets them."""
    a, kind, T = app.a, lst["kind"], s.T
    a.cfg.update(show_queue=True, queue_collapsed=lst["collapsed"], queue_rows=lst["rows"], list_tab=lst["tab"])
    a.qthumbs, a.hover = {}, lst["hover"]
    a.hist_off, total = lst.get("scroll") or (0, 0)
    a._scroll_total = lambda: total
    rows = [r for r in ROWS if lst["tab"] == "recent" or r[3] != "cal"]
    rows = [(rows * 2)[i] for i in range(lst["n"])]
    out, queue, connected, qerr = {}, [], True, None
    a.web = app.ns(connected=True, has_library=True, liked_state=lambda t: False, offline=bool(lst.get("note")), net_down=False,
                   has_playlists=not lst.get("again"), playlists=[], playlists_err=False, thumbs=dict(enumerate(covers, 1)))
    url = lambda th: th + 1 if isinstance(th, int) else None  # noqa: E731
    if kind == "rows" and lst["tab"] == "queue":
        queue = [{"name": n, "sub": sub, "url": url(th), "dur": dur} for n, sub, dur, th in rows]
        right = [s.fmt_time(r[2]) if r[2] else "" for r in rows]
    elif kind == "rows" and lst["tab"] == "lists":
        ps = [{"name": n, "sub": sub, "url": url(th), "n": dur or None} for n, sub, dur, th in rows]
        a._list_rows = lambda n: ps
        right = [T("pl_n", n=p["n"]) if p["n"] else "" for p in ps]
    elif kind == "rows":
        right = [f"{r[2]} min" if r[2] else "" for r in rows]
        thumb = lambda th: a._queue_thumb(url(th)) if isinstance(th, int) else th  # noqa: E731
        a._recent_rows = lambda n: [{"title": r[0], "sub": r[1], "thumb": thumb(r[3]), "right": t} for r, t in zip(rows, right)]
    if kind == "rows":
        out["items"] = [[r[0], r[1], t, r[3]] for r, t in zip(rows, right)]
    elif kind == "text":
        qerr = (lst["text"], {})
        out["text"] = T(lst["text"])
    elif kind == "connect":
        connected = bool(lst.get("again"))
        a.web.has_playlists = False
        keys = ("pl_need1", "pl_re2" if connected else "connect_line2") if lst["tab"] == "lists" else ("connect_line1", "connect_line2")
        out["text"] = [T(k) for k in keys]
    else:
        lines = [(t if lst["synced"] else None, text) for t, text in LINES[:lst["lines"]]]
        msg = lst["msg"]
        state = {"ly_loading": "loading", "ly_none": "none", "ly_instr": "instr", "ly_err": "err", "offline": "offline"}.get(msg, "ok")
        if msg == "waiting_title":
            a.st, a.last = {"ok": False}, None
        a.lyrics = app.ns(state=state, synced=lst["synced"], lines=lambda: lines, key=("t", "a"))
        a._lyric_index = lambda: lst["cur"]
        a.cfg["lyrics_off"] = {"t\ta": lst["off"]}
        out |= {"lines": lines, "message": T(msg) if msg else None}
    return out, (connected, queue, qerr)


@part
def list_card(px):
    """The card below the widget: queue, recent, playlists, lyrics."""
    rnd, app, out, behind = random.Random(21), WidgetApp(), [], {}
    covers = [abstract_cover(rnd, 100, 4) for _ in range(3)]
    cover_at = [px.add(c) for c in covers]
    for name, look, lst in list_states():
        sc = look["scale"]
        size = canvas(sc, True)
        if sc not in behind:
            img = wallpaper(rnd, *size)
            behind[sc] = img, px.add(img)
        app.set(look, VIEW, STRIP, covers[0], behind[sc][0], True)
        view, args = show_list(app, lst, covers)
        base, hits = app.a._render_base(*args)
        # what is above the list is compared in part "widget"
        box = (0, round(s.MAIN_H * sc), size[0], min(size[1], round((app.a.content_h + 6) * sc)))
        out.append({"name": name, "look": look, "view": VIEW if app.a.st["ok"] else VIEW | {"track": "none"},
                    "strip": STRIP, "song": SONGS["plain"], "cover": cover_at[0], "covers": cover_at,
                    "behind": behind[sc][1], "size": size, "hits": hits, "list": lst | view, "height": app.a.content_h, "box": box,
                    "out": px.add(base.crop(box))})
    app.a.root.destroy()
    return out


def stats_states():
    """(name, look, what is chosen) of every picture of the Stats tab."""
    st = {"period": "7", "top": "artists", "hover": None, "data": "both"}
    kinds = {f"period {p}": {"period": p} for p in ("7", "30", "365", "all", "y2025", "y2024", "m2025-02", "m2026-02")}
    kinds |= {f"{t} {p}": {"top": t, "period": p} for t in ("tracks", "hours") for p in ("7", "all")}
    kinds |= {f"{d} {p} {t}": {"data": d, "period": p, "top": t} for d in ("none", "one") for p, t in
              (("7", "artists"), ("all", "hours"), ("all", "tracks"), ("30", "artists"))}
    kinds |= {f"hover {h}": {"hover": h} for h in ("sp_7", "sp_30", "sly", "sl_hours", "sl_artists", "sr0", "sr2", "sb3")}
    kinds |= {f"hover {h} all": {"hover": h, "period": "all"} for h in ("sb0", "sb2", "sp_7")}
    kinds |= {"hover sup": {"hover": "sup", "period": "y2025"}, "hover swrap": {"hover": "swrap", "period": "y2025"}, "hover shist": {"hover": "shist"}, "hover sup month": {"hover": "sup", "period": "m2025-02"}}
    out = []

    def add(name, look, state):
        out.append((name, LOOK | look, st | state))
    for name, state in kinds.items():
        add(name, {}, state)
    for ui in ("material", "shadcn", "neu"):
        for light in (False, True):
            look = {"ui": ui, "light": light}
            for bg in ("solid", "glass", "clear"):
                add(f"{ui} light={light} {bg}", look | {"bg": bg}, {"period": "365", "hover": "sb4"})
            add(f"{ui} light={light} hours", look, {"top": "hours", "period": "y2025"})
            for sc in (0.6, 1.5, 1.8):
                add(f"{ui} light={light} x{sc}", look | {"scale": sc}, {"top": "tracks", "hover": "sr1"})
                add(f"{ui} light={light} hours x{sc}", look | {"scale": sc}, {"top": "hours", "period": "30"})
        for p in ("7", "30", "all", "y2025", "m2026-02"):
            add(f"{ui} Turkish {p}", {"ui": ui, "lang": "tr"}, {"period": p, "top": "hours" if p == "30" else "artists"})
    return out


@part
def stats_card(px):
    """The Stats tab."""
    from datetime import date, timedelta

    class Today(date):
        @classmethod
        def today(cls):
            return cls(2026, 3, 1)
    s.date = Today
    rnd = random.Random(23)

    def day(scale):
        names = ["Nova Harbor", "Çeşitli Sanatçılar ve Dostları Orkestrası", "東京", "A", "The Long Player Band"]
        art = {a: float(rnd.randint(1, 50) * scale) for a in rnd.sample(names, 3)}
        titles = ["Tidal Lines", "Şarkı", "A Very Long Title That Never Ends (Remastered 2011) [Live]", "夜明け"]
        return {"sec": sum(art.values()), "plays": rnd.randint(0, 90), "artists": art,
                "tracks": {f"{rnd.choice(titles)}\t{a}": v for a, v in art.items()},
                "hours": {str(h): rnd.uniform(0, 3000) for h in rnd.sample(range(24), 5)}}
    imported = {(date(2023, 6, 1) + timedelta(days=i)).isoformat(): day(90) for i in range(900)}
    live = {(date(2026, 1, 1) + timedelta(days=i)).isoformat(): day(60) for i in range(60)}
    one = {"2026-03-01": {"sec": 61.0, "plays": 1, "artists": {"A": 61.0}, "tracks": {"T\tA": 61.0}, "hours": {"13": 61.0}}}
    data = {"both": (live, imported), "none": ({}, {}), "one": (one, {})}
    app, out, behind = WidgetApp(), [], {}
    a = app.a
    cover = abstract_cover(rnd, 100, 4)
    cover_at = px.add(cover)
    for name, look, st in stats_states():
        sc = look["scale"]
        size = canvas(sc, True)
        if sc not in behind:
            img = wallpaper(rnd, *size)
            behind[sc] = img, px.add(img)
        app.set(look, VIEW, STRIP, cover, behind[sc][0], True)
        a.cfg.update(show_queue=True, queue_collapsed=False, list_tab="stats", stats_period=st["period"], stats_list=st["top"])
        lv, a.imported = data[st["data"]]
        a.stats = {"days": lv}
        a._sum_cache = a._imp_cache = (None,)
        a._streak_cache = None
        a.import_ver += 1
        a._index_imported()
        a.hover = st["hover"]
        base, hits = a._render_base(True, [], None)
        last_year = a._last_year_today() if st["period"] == "7" else None
        sm = a._stats_summary()
        box = (0, round(s.MAIN_H * sc), size[0], min(size[1], round((a.content_h + 6) * sc)))
        out.append({"name": name, "look": look, "view": VIEW, "strip": STRIP, "song": SONGS["plain"], "cover": cover_at, "behind": behind[sc][1],
                    "size": size, "hits": hits, "stats": st, "sum": sm, "last_year": last_year and last_year[0],
                    "since": [a._since(n) for n, _ in sm["top_a"]], "height": a.content_h, "box": box, "out": px.add(base.crop(box))})
    a.root.destroy()
    return out


@part
def recap(px):
    """The yearly recap, and its smaller picture for the window."""
    rnd, app, out = random.Random(24), WidgetApp(), []
    a, cover = app.a, abstract_cover(rnd, 100, 4)
    cover_at = px.add(cover)
    long = "A Very Long Title That Never Ends (Remastered 2011) [Live] \tÇeşitli Sanatçılar ve Dostları Orkestrası"
    full = {"total": 1234567.0, "plays": 12345, "months": [float(i * 7 % 12) for i in range(12)], "wdays": [3.0, 9.0, 9.0, 1.0, 0.0, 2.0, 5.0],
            "hours": [float(i * 5 % 24) for i in range(24)], "streak": 41,
            "artists": [("Çeşitli Sanatçılar, İnci & Gökçe ve Dostları Orkestrası", 90000.0), ("東京事変", 80000.0), ("A", 7000.0), ("🌊", 600.0), ("Last", 59.0)],
            "tracks": [(long, 5000.0), ("夜明けのうた\t星野", 4000.0), ("No artist\t", 300.0), ("Short\tA", 200.0), ("Fifty Characters Of A Title Here Now\tSomebody", 59.0)]}
    few = {"total": 61.0, "plays": 1, "months": [0.0] * 11 + [61.0], "wdays": [0.0] * 6 + [61.0], "hours": [0.0] * 24, "streak": 1,
           "artists": [("A", 61.0)], "tracks": [("T\tA", 61.0), ("U\tB", 60.0)]}
    none = {"total": 0, "plays": 0, "months": [0.0] * 12, "wdays": [0.0] * 7, "hours": [0.0] * 24, "streak": 0, "artists": [], "tracks": []}
    for ui in ("material", "shadcn", "neu"):
        for light, lang, data in ((False, "en", full), (True, "tr", full), (True, "en", few), (False, "tr", none)):
            look = LOOK | {"ui": ui, "light": light, "lang": lang, "scale": 0.85}
            app.set(look, VIEW, STRIP, cover, None)
            a._render_base(True, [], None)
            a._year_data = lambda year: data
            img = a._render_recap(2025)
            sc = 720 / img.height
            small = img.resize((round(img.width * sc), 720), s.Image.Resampling.LANCZOS)
            out.append({"look": look, "cover": cover_at, "data": data, "out": px.add(img), "small": px.add(small)})
    a.root.destroy()
    return out


@part
def dialog_parts(px):
    """The windows' buttons and text field, as drawn before Tk shows them."""
    from types import SimpleNamespace
    from PIL import ImageTk
    rnd, app, out = random.Random(21), WidgetApp(), []
    cover, drawn, real = abstract_cover(rnd, 300, 4), [], ImageTk.PhotoImage

    def record(img):
        drawn.append(img)
        return real(img)
    ImageTk.PhotoImage = record
    for ui in ("material", "shadcn", "neu"):
        for light in (False, True):
            for scale in (1, 1.5):
                look = LOOK | {"ui": ui, "light": light, "scale": scale}
                app.set(look, VIEW, STRIP, cover, None)
                a = app.a
                P = a.pal_to
                d = object.__new__(s._Dialog)
                d.app, d.P = SimpleNamespace(dpi=scale), P
                d.Pbg = P["surface"] if ui == "shadcn" else P["surface_high"]
                d.bg, d.fg, d.ff, d.ffb = s._hx(d.Pbg), s._hx(P["on_surface"]), "Segoe UI", "Segoe UI"
                case = {"look": look, "seed": a.seed, "buttons": [], "fields": []}
                for kind in ("filled", "tonal", "text"):
                    for small in (False, True):
                        for text in ("Connect", "＋ Sıraya ekle"):
                            drawn.clear()
                            s.PillButton(d, a.root, text, None, kind=kind, small=small)
                            case["buttons"].append({"kind": kind, "small": small, "text": text, "out": [px.add(i) for i in drawn]})
                for width in (470, 480):
                    drawn.clear()
                    d.entry_box(a.root, width)
                    case["fields"].append({"width": width, "out": [px.add(i) for i in drawn]})
                out.append(case)
    ImageTk.PhotoImage = real
    a.root.destroy()
    return out


def client_picture(top):
    """What a window shows inside its frame."""
    import ctypes
    from ctypes import wintypes
    user, gdi = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
    for f in (user.GetDC, gdi.CreateCompatibleDC, gdi.CreateCompatibleBitmap, gdi.SelectObject, user.GetParent):
        f.restype = ctypes.c_void_p
        f.argtypes = [ctypes.c_void_p] + [ctypes.c_int] * 2 if f is gdi.CreateCompatibleBitmap else \
            [ctypes.c_void_p] * (2 if f is gdi.SelectObject else 1)
    hwnd = user.GetParent(top.winfo_id())
    r = wintypes.RECT()
    user.GetClientRect(ctypes.c_void_p(hwnd), ctypes.byref(r))
    screen = user.GetDC(None)
    dc = gdi.CreateCompatibleDC(screen)
    bmp = gdi.CreateCompatibleBitmap(screen, r.right, r.bottom)
    gdi.SelectObject(dc, bmp)
    user.PrintWindow(ctypes.c_void_p(hwnd), ctypes.c_void_p(dc), 3)
    head = (ctypes.c_uint32 * 10)(40, r.right, (-r.bottom) & 0xFFFFFFFF, 1 | 32 << 16)
    data = ctypes.create_string_buffer(r.right * r.bottom * 4)
    gdi.GetDIBits(ctypes.c_void_p(dc), ctypes.c_void_p(bmp), 0, r.bottom, data, head, 0)
    gdi.DeleteDC(ctypes.c_void_p(dc))
    gdi.DeleteObject(ctypes.c_void_p(bmp))
    user.ReleaseDC(None, ctypes.c_void_p(screen))
    return Image.frombuffer("RGB", (r.right, r.bottom), data, "raw", "BGRX", 0, 1)


@part
def dialogs(px):
    """The windows as Tk shows them to look at beside Rust's; no account, no real data."""
    import ctypes
    from types import SimpleNamespace
    rnd, app, out = random.Random(25), WidgetApp(), []
    a, cover = app.a, abstract_cover(rnd, 300, 4)
    small = [abstract_cover(rnd, 64, 3) for _ in range(3)]
    cover_at, small_at = px.add(cover), [px.add(c) for c in small]
    names = [("Golden Hour Drive", "The Paper Moons"), ("Şarkıların Sonuna Kadar Uzanan Çok Uzun Bir Ad", "Çeşitli Sanatçılar, İnci & Gökçe"),
             ("夜明けのうた そして続く長い物語", "星野"), ("A", "B"), ("Fuego 🔥", "Şebnem"), ("Tidal Lines", "Nova Harbor"), ("Golden Years", "Nova Harbor")]
    names += [(f"Golden Song {i}", "The Paper Moons") for i in range(12)]
    days = {}
    for i, day in enumerate(("2021-03-04", "2021-08-09", "2023-02-05", "2024-06-07", "2024-12-31", "2025-01-01", "2025-07-08")):
        tracks = {f"{t}\t{n.split(', ')[0]}": float(rnd.randint(1, 90) * 100) for t, n in names if rnd.random() < .8 or i == 0}
        artists = {}
        for k, v in tracks.items():
            artists[k.split("\t")[1]] = artists.get(k.split("\t")[1], 0.0) + v
        days[day] = {"sec": sum(tracks.values()), "plays": len(tracks), "artists": artists, "tracks": tracks,
                     "counts": {k: rnd.randint(1, 9) for k in tracks}, "hours": {"9": 100.0, str(10 + i): 900.0}}
    items = [{"id": "x", "uri": "spotify:track:x", "name": t, "artist": n, "dur": 61.0 + 37 * i, "img": f"u{i % 4}" if i % 4 < 3 else None}
             for i, (t, n) in enumerate(names[:8])]
    track = {"name": "Golden Hour Drive", "artists": [{"name": "The Paper Moons", "uri": "spotify:artist:1"}, {"name": "Nova Harbor", "uri": "spotify:artist:2"}],
             "album": {"name": "Coastline", "uri": "spotify:album:1", "album_type": "album", "release_date": "2025-03-14",
                       "release_date_precision": "day", "total_tracks": 12},
             "duration_ms": 214000, "track_number": 3, "disc_number": 2, "explicit": True, "external_ids": {"isrc": "TRABC2500001"}}
    setup = s._Dialog._setup

    def unseen(self, *args):
        self_ok = setup(self, *args)
        # Tk paints on the screen only: there, but invisible and transparent for the mouse
        self.top.geometry("+50+50")
        self.top.attributes("-alpha", 0.0)
        self.top.update_idletasks()
        user, hwnd = ctypes.windll.user32, int(self.top.frame(), 16)
        user.SetWindowLongW(hwnd, -20, user.GetWindowLongW(hwnd, -20) | 0x20)
        self.top.focus_force = lambda: None
        return self_ok
    s._Dialog._setup = unseen
    a._position = lambda: (50.0, 214.0)
    a.stats, a.imported = {"days": days}, {}
    a.import_ver += 1
    a._index_imported()

    def add(name, kind, ui, light, lang, dpi, **data):
        look = LOOK | {"ui": ui, "light": light, "lang": lang, "scale": dpi}
        app.set(look, VIEW, STRIP, cover, None)
        a._render_base(True, [], None)
        a.root.tk.call("tk", "scaling", 96 * dpi / 72)
        a.web = SimpleNamespace(connected=data.get("connected", True), current=None, liked_state=lambda t: True, has_control=True,
                                thumbs={f"u{i}": c for i, c in enumerate(small)})
        a.cfg["client_id"] = ""
        if kind == "connect":
            d = s.ConnectDialog(a, reauth=data["reauth"])
        elif kind == "search":
            d = s.SearchDialog(a)
            if data["connected"]:
                d._show(items)
        elif kind == "song":
            d = s.SongDialog(a)
            if data["loaded"]:
                d._apply({"t": track})
        elif kind == "history":
            d = s.HistoryDialog(a, data["query"])
        elif kind == "recap":
            d = s.RecapWindow(a, 2025)
        else:
            d = s.AlarmDialog(a)
        for _ in range(12):
            d.top.update()
            time.sleep(0.02)
        out.append({"name": name, "kind": kind, "look": look, "data": data, "cover": cover_at, "small": small_at, "days": days, "items": items,
                    "track": track, "out": px.add(client_picture(d.top))})
        d.close()
    add("connect", "connect", "material", False, "en", 1, reauth=False)
    add("connect again", "connect", "shadcn", True, "tr", 1.5, reauth=True)
    add("connect neu", "connect", "neu", True, "en", 1, reauth=True)
    add("search", "search", "neu", False, "en", 1, connected=True)
    add("search 150", "search", "material", True, "tr", 1.5, connected=True)
    add("search no account", "search", "shadcn", False, "en", 1, connected=False)
    add("song", "song", "shadcn", False, "en", 1, loaded=True)
    add("song short", "song", "material", True, "tr", 1, loaded=False)
    add("song neu", "song", "neu", True, "tr", 1.5, loaded=True)
    add("history", "history", "material", False, "en", 1, query="golden")
    add("history all", "history", "shadcn", True, "tr", 1, query="o")
    add("history neu", "history", "neu", False, "en", 1.5, query="nova")
    add("recap", "recap", "material", False, "en", 1)
    add("recap neu", "recap", "neu", True, "tr", 1)
    s._Dialog._setup = setup
    a.root.destroy()
    return out


if __name__ == "__main__":
    if sys.argv[1:2] in (["sheet"], ["lists"]):
        {"sheet": sheet, "lists": lists}[sys.argv[1]](sys.argv[2])
        sys.exit()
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
