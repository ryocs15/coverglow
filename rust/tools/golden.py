"""Run the frozen Python app (1.4.1) on fixed inputs and write the expected outputs for the Rust tests.

Same isolation as tools/screenshots.py: coverglow.py is copied to a temp folder and imported from
there, so the real config, token, stats and history are never loaded. Run from the repo root:
    python rust/tools/golden.py
Writes rust/lang/{tr,en}.json and rust/tests/golden/*. dpapi_config.json only decrypts for this
Windows user, so it is git-ignored.
"""
import base64
import json
import os
import random
import shutil
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RUST = os.path.join(ROOT, "rust")
OUT = os.path.join(RUST, "tests", "golden")
TMP = tempfile.mkdtemp()
shutil.copy(os.path.join(ROOT, "coverglow.py"), TMP)
shutil.copytree(os.path.join(ROOT, "fonts"), os.path.join(TMP, "fonts"))
with open(os.path.join(TMP, "config.json"), "w", encoding="utf-8") as f:
    json.dump({"lang": "en", "startup": False, "memory": False, "toast": False}, f)
sys.path.insert(0, TMP)
import coverglow as s  # noqa: E402

s.CACHE_DIR = os.path.join(TMP, "cache")
written = []


def put(rel, data, base=OUT, indent=1):
    path = os.path.join(base, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=indent)
    written.append(os.path.relpath(path, ROOT))


# string tables; the one text that 1.4.1 forgot (it shows the key), added with the user's yes
s.STRINGS["tr"]["sl_hours"], s.STRINGS["en"]["sl_hours"] = "Saat", "Hours"
for lang in ("tr", "en"):
    put(f"{lang}.json", s.STRINGS[lang], base=os.path.join(RUST, "lang"))

# rounding
random.seed(7)
xs = [0.5, 1.5, 2.5, -0.5, 0.25, 0.35, 2.675, 1e-9, 123.45, 0.05]
xs += [random.uniform(-1000, 1000) for _ in range(100)]
xs += [random.randint(0, 20000) / 20 for _ in range(100)]   # many exact halves at 1 digit
put("round.json", {"round": [[x, round(x)] for x in xs], "round1": [[x, round(x, 1)] for x in xs]},
    indent=None)


# palettes
def col(p):
    return {k: list(v) for k, v in p.items()}


seeds = [(random.random(), random.random()) for _ in range(40)] + [v for _n, v in s.ACCENTS] + [(0.1, 0.05)]
cases = []
for seed in seeds:
    for light in (True, False):
        pick = s.pick_shadcn(seed)
        cases.append({
            "seed": list(seed), "light": light,
            "scheme": col(s.build_scheme(seed, light)),
            "shadcn": col(s.build_shadcn(light)),
            "shadcn_accent": col(s.build_shadcn(light, accent=seed)),
            "pick_shadcn": pick,
            "shadcn_theme": col(s.build_shadcn(light, theme=pick)),
            "pick_neu": s.pick_neu(seed, light),
            "neu": col(s.build_neu(light, seed)),
        })
okl = [[list(v), list(s.oklch(*v))] for side in s.SHADCN_ZINC.values() for v in side.values()]
okl += [[list(v), list(s.oklch(*v))] for t in s.SHADCN_THEMES.values() for v in t]


def rc():
    return tuple(random.randint(0, 255) for _ in range(3))


mixes = []
for _ in range(20):
    a, b = rc(), rc()
    for t in (0, 0.25, 0.5, 0.75, 1):
        mixes.append([list(a), list(b), t, list(s.mix(a, b, t))])
reads = []
for _ in range(20):
    fg, bg, to = rc(), rc(), rc()
    reads.append([list(fg), list(bg), list(to), list(s.readable(fg, bg, to))])
put("palette.json", {"cases": cases, "oklch": okl, "mix": mixes, "readable": reads}, indent=None)

# formatting
fmt = {}
for lang in ("tr", "en"):
    s.LANG = lang
    vals = [0, 59, 60, 3599, 3600, 359999, 360000, 6170 * 3600, 1234567]
    fmt[lang] = {"fmt_int": [[v, s.fmt_int(v)] for v in vals],
                 "fmt_dur": [[v, s.fmt_dur(v)] for v in vals],
                 "fmt_time": [[v, s.fmt_time(v)] for v in vals]}
s.LANG = "en"
put("fmt.json", fmt)

# lyrics
texts = ["[00:01.50]a\n[01:00.00][00:30.00]b\nplain line",
         "[ar:Name]\n[ti:Song]\n[00:05.00]x",
         "[00:01.00]a\r\n[00:02.00]b\r\n",
         "[00:01.00]a\r[00:02.00]b\x0b[00:03.00]c\u2028[00:04.00]d",
         "[0:5]five\n[ 00:07.5 ]spaced\n[00:03.00]  padded text  ",
         "[00:10.00]\n[00:09.00]dup\n[00:09.00]dup2\n[xx]bad\n[00:08.00]ok",
         ""]
put("lyrics.json", [[t, [list(x) for x in s.Lyrics.parse(t)]] for t in texts])


# import
def ext(ts, title, artist, ms):
    return {"ts": ts, "ms_played": ms, "master_metadata_track_name": title,
            "master_metadata_album_artist_name": artist}


files = {
    "a_extended.json": [
        ext("2025-06-01T12:00:41Z", "Song", "Artist", 200000),
        ext("2025-06-01T12:10:00Z", "Short", "Artist", 10000),
        ext("2025-06-01T12:20:00Z", None, None, 90000),          # podcast
        ext("2025-06-01T22:30:00Z", "Late", "Gece Kuşu", 180000),  # late_utc_play: next day at UTC+3
        ext("2025-06-02T08:00:00Z", "Zero", "Artist", 0),
        "not a record",
        ext("2025-06-02T09:00:10Z", "東京 🎵", "Sezen Aksu, Other", 8000),
        ext("2025-06-02T09:00:50Z", "東京 🎵", "Sezen Aksu, Other", 40000),
    ],
    "b_account.json": [
        {"endTime": "2025-06-01 12:00", "msPlayed": 200000, "trackName": "Song", "artistName": "Artist"},
        {"endTime": "2025-06-03 10:00", "msPlayed": 120000, "trackName": "Ep", "artistName": "Show",
         "podcastName": "Show"},
        {"endTime": "2025-06-03 11:00", "msPlayed": 35000, "trackName": "Song", "artistName": "Artist"},
    ],
    "c_more.json": [ext("2015-06-01T12:00:00Z", "Old", "Ancient", 200000),
                    ext("2025-06-01T12:30:00Z", "Song", "Artist", 61234),
                    # Turkey was UTC+2 then; Python on Windows uses today's UTC+3: the next day
                    ext("2015-01-10T21:30:00Z", "Winter", "Ancient", 40000)],
}
paths = []
for name, recs in files.items():
    put(f"import/{name}", recs)
    paths.append(os.path.join(OUT, "import", name))
s.STATS_IMPORT_PATH = os.path.join(TMP, "stats_import.json")
summary = s.import_spotify_history(paths)
with open(s.STATS_IMPORT_PATH, encoding="utf-8") as f:
    written_file = json.load(f)
put("import_expected.json", {"summary": summary, "file": written_file,
                             "loaded": s.load_imported_history()})

# addresses
import urllib.parse  # noqa: E402

q = "a&b=c+d /é ışığı 東京~*-_.!'()"
put("query.json", {"value": q, "out": urllib.parse.urlencode({"q": q, "b c": "1"})})

# Spotify's replies, and what the account makes of them
def img(url, w=None):
    return {"url": url} if w is None else {"url": url, "width": w}


def track(name, artists=("A",), images=(), dur=61000, **more):
    return dict({"type": "track", "id": "id-" + name, "name": name, "duration_ms": dur,
                 "artists": [{"name": a, "uri": "spotify:artist:" + a} for a in artists],
                 "album": {"uri": "spotify:album:x", "images": list(images)}}, **more)


sizes = [img("b", 640), img("m", 300), img("s", 64)]
queues = [
    {"currently_playing": track("Now", ("X", "Y")), "queue": [
        track("One", ("A", "B"), sizes), track("Small only", images=[img("s", 64), img("t", 32)]),
        track("No size", images=[img("p"), img("q")]), track("Local", (), id=None), track("Şarkı 東京", dur=None),
        track("Sixth")]},
    {"currently_playing": {"type": "episode", "id": "e", "name": "Ep", "show": {"uri": "spotify:show:s"}}, "queue": [
        {"type": "episode", "id": "e1", "name": "Own picture", "duration_ms": 3600500, "images": sizes,
         "show": {"name": "Show"}},
        {"type": "episode", "id": "e2", "name": "Show's", "show": {"name": "Show", "images": sizes}}]},
    {"currently_playing": None, "queue": None}, {},
]
pages = [{"items": [
    None, {"name": "No uri"}, {"name": "A", "uri": "spotify:playlist:1", "images": None, "owner": None, "tracks": {"total": 3}},
    {"name": "B", "uri": "spotify:playlist:2", "images": sizes, "owner": {"display_name": "Me"}, "items": {"total": 0}},
    {"name": "C", "uri": "spotify:playlist:3", "images": [img("p")], "owner": {"display_name": None}}]}, {"items": None}]
devs = [{"devices": [{"id": "1", "name": "PC", "type": "Computer", "is_active": True}, {"id": None, "name": "x"},
                     {"id": "2"}]}, {"devices": None}, {}]
got = {"queue": [], "playlists": [], "devices": []}
s.SpotifyWeb._run = lambda self: None
s.SpotifyWeb._load_thumbs = lambda self, urls: None
for r in queues:
    web = s.SpotifyWeb({"client_id": "c", "refresh_token": "r"})
    web._api = lambda path, *a, **k: r
    web._fetch()
    got["queue"].append([r, web.current, web.queue])
for r in pages:
    web._api = lambda path, *a, **k: r
    web._fetch_playlists()
    got["playlists"].append([r, web.playlists])
for r in devs:
    web._api = lambda path, *a, **k: r
    got["devices"].append([r, web.devices()])
put("spotify.json", got)

# lrclib's replies, and what the lyrics tab makes of them
import urllib.error  # noqa: E402

LRC = "[00:01.00]Hello\r\n[ar:x]\n[00:02.50]\n[00:04.00]World"
cases = []
for song, exact, search in [
    (["T", "A, B", "Album", 200.5], {"syncedLyrics": LRC, "plainLyrics": "x"}, None),
    (["Şarkı", "A", "", 0], None, [{"plainLyrics": "p"}, {"syncedLyrics": LRC}]),
    (["T", "A", "Al", 61.5], None, [{"plainLyrics": " one \r\n\ntwo\n"}]),
    (["T", "A", "Al", 61], None, []),
    (["T", "A", "Al", 61], {"instrumental": True, "plainLyrics": "x"}, None),
    (["T", "A", "Al", 61], {"syncedLyrics": None, "plainLyrics": ""}, None),
    (["T", "A", "Al", 61], {"syncedLyrics": "no times"}, None),
]:
    ly, asked = s.Lyrics(), []

    def get(path, params):
        asked.append(path + "?" + urllib.parse.urlencode(params))
        if path == "/get" and exact is None:
            raise urllib.error.HTTPError("u", 404, "x", {}, None)
        return exact if path == "/get" else search
    ly._get, ly.key = get, tuple(song[:2])
    ly._fetch(ly.key, song[2], song[3])
    cases.append({"song": song, "exact": exact, "search": search, "asked": asked,
                  "state": ly.state, "synced": ly.synced, "lines": ly.lines()})
put("lyrics_replies.json", cases)

# the Stats tab: every period, on several made-up days
from datetime import date, timedelta  # noqa: E402
from types import SimpleNamespace  # noqa: E402


def make_day(rnd, scale):
    names = ["A", "Şarkı", "C", "D, E", "東京"]
    art = {a: float(rnd.randint(0, 5) * 60 * scale) for a in rnd.sample(names, 3)}   # many equal times
    d = {"sec": sum(art.values()) + rnd.choice((0, 0.5)), "plays": rnd.randint(0, 40), "artists": art,
         "tracks": {f"T{rnd.randint(1, 4)}\t{a}": v for a, v in art.items()}}
    if rnd.random() < .8:
        d["hours"] = {str(h): rnd.uniform(0, 3000) for h in rnd.sample(range(24), 4)}
    return d


rnd = random.Random(11)
imported = {(date(2023, 1, 20) + timedelta(days=i)).isoformat(): make_day(rnd, 2) for i in range(1100) if rnd.random() < .7}
live = {(date(2025, 11, 1) + timedelta(days=i)).isoformat(): make_day(rnd, 3) for i in range(125) if rnd.random() < .8}
live["2024-02-28"] = make_day(rnd, 1)
cases = []
for today in ("2026-03-01", "2026-01-01", "2024-02-29", "2026-02-28", "2025-12-31"):
    class Today(date):
        @classmethod
        def today(cls):
            return cls.fromisoformat(today)
    s.date = Today
    for name, lv, im in (("both", live, imported), ("live", live, {}), ("none", {}, {})):
        app = SimpleNamespace(cfg={}, stats={"days": lv}, imported=im, import_ver=0, _streak_cache=None)
        for fn in ("_stat_get", "_streaks", "_stats_summary", "_since", "_index_imported", "_last_year_today"):
            setattr(app, fn, getattr(s.App, fn).__get__(app))
        app._index_imported()
        sums = []
        for period in ("7", "30", "365", "all", "y2025", "y2024", "m2025-02", "m" + today[:7], "m2025-12"):
            for s.LANG in ("tr", "en"):
                app.cfg["stats_period"], app._sum_cache, app._imp_cache = period, (None,), (None,)
                sums.append([period, s.LANG, app._stats_summary()])
        since = [app._since(a) for a in ("A", "D, E", "nobody")]
        cases.append({"today": today, "data": name, "sums": sums, "streaks": app._streaks(), "since": since,
                      "last_year": app._last_year_today()})
put("summary.json", {"live": live, "imported": imported, "cases": cases}, indent=None)


# search in the listening history, and the numbers of a year
def heard_day(rnd):
    names = [("Gece", "Şarkıcı İnci"), ("ISINMA", "Ilgaz"), ("Été", "Beyoncé"), ("夜明けのうた", "星野"), ("Gece", "Other"), ("ﬁne", "Straße"),
             ("No artist", "")] + [(f"Song {i}", f"Artist {i % 12}") for i in range(200)]
    tracks = {f"{t}\t{a}": rnd.uniform(20, 900) for t, a in rnd.sample(names, 9)}
    artists = {}
    for k, v in tracks.items():
        artists[k.partition("\t")[2]] = artists.get(k.partition("\t")[2], 0.0) + v
    return {"sec": rnd.choice((30.0, sum(tracks.values()))), "plays": rnd.randint(1, 20), "artists": artists, "tracks": tracks,
            "counts": {k: rnd.randint(1, 4) for k in list(tracks)[:6]}, "hours": {str(h): rnd.uniform(1, 3000) for h in rnd.sample(range(24), 3)}}


rnd = random.Random(12)
im = {(date(2023, 11, 20) + timedelta(days=i)).isoformat(): heard_day(rnd) for i in range(500) if rnd.random() < .8}
lv = {(date(2025, 3, 1) + timedelta(days=i)).isoformat(): heard_day(rnd) for i in range(60) if rnd.random() < .8}
app = SimpleNamespace(cfg={}, stats={"days": lv}, imported=im, import_ver=0, _norm=s.App._norm)
for fn in ("_stat_get", "_index_imported", "_history_index", "history_search", "_year_data"):
    setattr(app, fn, getattr(s.App, fn).__get__(app))
app._index_imported()
texts = ["İnci ILGAZ ı i I", "ŞARKI şçğüö", "Été Ångström", "ﬁne ﬀ", "Straße", "夜明けのうた ガ", "한국어", "ΣΊΣΥΦΟΣ", "", "Ⅷ ½"]
searches = [[q, app.history_search(q)] for q in ("gece", "INCI", "ete beyonce", "星野", "song", "artist 1 song", "zzz", "", "  ", "fine", "o")]
put("index.json", {"live": lv, "imported": im, "norm": [[t, s.App._norm(t)] for t in texts], "searches": searches,
                   "years": {y: app._year_data(y) for y in (2023, 2024, 2025, 2020)}}, indent=None)

# a token encrypted by Python's DPAPI code (fake value)
put("dpapi_config.json", {"client_id": "x",
                          "refresh_token_enc": base64.b64encode(s._dpapi(b"secret-rt", True)).decode()})

for w in written:
    print("wrote", w)
