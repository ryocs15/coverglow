"""Small tests for the risky core logic. Run: python test_core.py (or pytest)."""
import json
import math
import os
import tempfile
import threading
import time
import urllib.error
from types import SimpleNamespace

import coverglow as s

s.CACHE_DIR = tempfile.mkdtemp()   # never the real cache next to coverglow.py


def test_import_dedupes_both_export_formats():
    d = tempfile.mkdtemp()
    ext = [  # extended history (ts with seconds, UTC)
        {"ts": "2025-06-01T12:00:41Z", "ms_played": 200000,
         "master_metadata_track_name": "Song", "master_metadata_album_artist_name": "Artist"},
        {"ts": "2025-06-01T12:10:00Z", "ms_played": 10000,  # under 30 s: time counts, play does not
         "master_metadata_track_name": "Short", "master_metadata_album_artist_name": "Artist"},
        {"ts": "2025-06-01T12:20:00Z", "ms_played": 90000,  # podcast: skipped
         "master_metadata_track_name": None, "master_metadata_album_artist_name": None},
    ]
    acc = [  # account data: same listen at minute precision
        {"endTime": "2025-06-01 12:00", "msPlayed": 200000, "trackName": "Song", "artistName": "Artist"},
    ]
    p1, p2 = os.path.join(d, "a.json"), os.path.join(d, "b.json")
    json.dump(ext, open(p1, "w", encoding="utf-8"))
    json.dump(acc, open(p2, "w", encoding="utf-8"))
    s.STATS_IMPORT_PATH = os.path.join(d, "stats_import.json")
    res = s.import_spotify_history([p1, p2])
    assert res["n"] == 2, res  # Song once + Short
    day = next(iter(s.load_imported_history().values()))
    assert day["plays"] == 1 and day["sec"] == 210.0, day
    assert day["counts"] == {"Song\tArtist": 1}, day


def test_stat_get_takes_larger_day():
    app = SimpleNamespace(stats={"days": {"d1": {"sec": 50}, "d2": {"sec": 500}}},
                          imported={"d1": {"sec": 100}, "d2": {"sec": 100}, "d3": {"sec": 7}})
    assert s.App._stat_get(app, "d1")["sec"] == 100
    assert s.App._stat_get(app, "d2")["sec"] == 500
    assert s.App._stat_get(app, "d3")["sec"] == 7
    assert s.App._stat_get(app, "missing") is None


def test_lyrics_parse():
    out = s.Lyrics.parse("[00:01.50]a\n[01:00.00][00:30.00]b\nplain line")
    assert out == [(1.5, "a"), (30.0, "b"), (60.0, "b")], out


def test_tick_keeps_running_after_error():
    calls = []

    def boom():
        raise RuntimeError("draw error")
    app = SimpleNamespace(_tick_body=boom, _tick=None,
                          root=SimpleNamespace(after=lambda ms, fn: calls.append(ms)))
    try:
        s.App._tick(app)
    except RuntimeError:
        pass
    assert len(calls) == 1, "next frame not scheduled after an error"


def test_config_encrypts_token_and_migrates_plaintext():
    s.CONFIG_PATH = os.path.join(tempfile.mkdtemp(), "config.json")
    json.dump({"client_id": "x", "refresh_token": "secret-rt"}, open(s.CONFIG_PATH, "w"))
    c = s.Config()  # old plain-text file: encrypted on load
    assert c["refresh_token"] == "secret-rt"
    raw = open(s.CONFIG_PATH, encoding="utf-8").read()
    assert "secret-rt" not in raw and "refresh_token_enc" in raw, raw
    assert s.Config()["refresh_token"] == "secret-rt"  # round trip


def test_corrupt_config_is_set_aside_not_overwritten():
    s.CONFIG_PATH = os.path.join(tempfile.mkdtemp(), "config.json")
    open(s.CONFIG_PATH, "w").write("")  # e.g. empty after a power cut
    c = s.Config()
    c["x"] = 1
    c.save()
    assert open(s.CONFIG_PATH + ".bad").read() == ""
    assert json.load(open(s.CONFIG_PATH))["x"] == 1


def _web(rt, post):
    saved = []
    cfg = {"refresh_token": rt, "client_id": "c"}
    cfg = type("C", (dict,), {"save": lambda self: saved.append(dict(self))})(cfg)
    web = SimpleNamespace(cfg=cfg, access=None, expires=0.0, token_lock=threading.Lock(),
                          _post_token=post, _set=lambda *a: None)
    web._refresh_token = lambda: s.SpotifyWeb._refresh_token(web)
    return web


def test_parallel_token_refresh_keeps_the_rotated_token():
    calls = []

    def post(data):  # Spotify rotates: the old token works once
        calls.append(data["refresh_token"])
        time.sleep(0.05)
        if data["refresh_token"] != "rt1":
            raise urllib.error.HTTPError("u", 400, "invalid_grant", {}, None)
        return {"access_token": "a", "expires_in": 3600, "refresh_token": "rt2"}
    web = _web("rt1", post)
    ths = [threading.Thread(target=s.SpotifyWeb._ensure_token, args=(web,)) for _ in range(3)]
    for t in ths:
        t.start()
    for t in ths:
        t.join()
    assert calls == ["rt1"] and web.cfg["refresh_token"] == "rt2", (calls, web.cfg)


def test_refused_token_is_not_deleted_if_a_newer_one_was_saved():
    def post(data):  # a reconnect saves a new token while this refresh is in flight
        web.cfg["refresh_token"] = "new"
        raise urllib.error.HTTPError("u", 400, "invalid_grant", {}, None)
    web = _web("old", post)
    try:
        s.SpotifyWeb._ensure_token(web)
    except urllib.error.HTTPError:
        pass
    assert web.cfg["refresh_token"] == "new"


def test_volume_left_low_by_a_killed_run_is_restored():
    vol = SimpleNamespace(v=0.02, get=lambda: vol.v, set=lambda x: setattr(vol, "v", x))
    cfg = type("C", (dict,), {"save": lambda self: None})(vol_restore=0.7, react=False)
    app = SimpleNamespace(cfg=cfg, volume=vol, _vol_pending=0.7, level=0.0, _lvl_lo=None,
                          _duck=None, _duck_fade=None)
    app._vol_mark = lambda v: s.App._vol_mark(app, v)
    s.App._audio_tick(app, 0.0, {"ok": True}, False)
    assert vol.v == 0.7 and "vol_restore" not in cfg and app._vol_pending is None


def test_neumorphic_theme_follows_the_cover():
    assert s.pick_neu((0.58, 0.6), True) == "buz"      # blue cover, light
    assert s.pick_neu((0.78, 0.6), False) == "erik"    # purple cover, dark
    assert s.pick_neu((0.1, 0.05), True) == "" and s.pick_neu((0.1, 0.05), False) == "grafit"
    p = s.build_neu(True, (0.58, 0.6))
    assert p["surface"] == (0xe4, 0xeb, 0xf2) and p["hi"] == (0xfb, 0xfd, 0xff), p


def test_shadcn_from_cover_uses_the_nearest_shadcn_theme():
    assert s.pick_shadcn((0.6, 0.65)) == "blue" and s.pick_shadcn((0.0, 0.7)) == "red"
    assert s.pick_shadcn((0.3, 0.05)) is None   # grey cover: plain zinc
    p = s.build_shadcn(False, theme="blue")
    assert p["primary"] == s.oklch(0.424, 0.199, 265.638), p["primary"]


def test_accent_text_is_made_readable():
    bg, tx = s.hexc("#e9eaec"), s.hexc("#4a4d55")
    c = s.readable(s.hexc("#8fb996"), bg, tx)   # RYOCS green on its light card: 1.8:1 as is
    lc, lb = s._lum(c), s._lum(bg)
    assert (max(lc, lb) + .05) / (min(lc, lb) + .05) >= 4.5 and c != tx, c
    dark = s.hexc("#28342a")
    assert s.readable(dark, bg, tx) == dark   # already readable: unchanged


def test_toast_goes_to_the_chosen_corner():
    area = SimpleNamespace(left=1920, top=0, right=3840, bottom=1040)   # second monitor, taskbar 40
    assert s.toast_xy(area, 300, 80, "br", 16) == (3524, 944)
    assert s.toast_xy(area, 300, 80, "tl", 16) == (1936, 16)
    assert s.toast_xy(area, 300, 80, "tr", 16) == (3524, 16)
    assert s.toast_xy(area, 300, 80, "bl", 16) == (1936, 944)


def test_frame_pacing_keeps_the_chosen_rate_despite_late_timers():
    due = 0.0
    for i in range(1, 301):   # Windows wakes up on a 15.6 ms grid, never early
        woke = math.ceil(due / 0.015625) * 0.015625
        due = s.next_due(due, woke, 1000 / 30)
    assert abs(due - 10.0) < 0.05, due            # 300 frames at 30 fps = 10 s, not ~14 s
    assert s.next_due(1.0, 5.0, 1000 / 60) == 5.0  # far behind (sleep): no catch-up burst
    assert abs(s.ease(0.3, 32) - (1 - 0.7 ** 2)) < 1e-9   # one 30 fps frame = two 60 fps frames


def test_update_takes_only_a_newer_installer_from_this_repo():
    good = {"name": "CoverglowSetup.exe", "size": 3, "digest": "sha256:ABC",
            "browser_download_url": s.UPDATE_PREFIX + "v99.0.0/CoverglowSetup.exe"}
    u = s.pick_update({"tag_name": "v99.0.0", "assets": [good]})
    assert u == {"tag": "v99.0.0", "url": good["browser_download_url"], "size": 3, "sha256": "abc"}
    assert s.pick_update({"tag_name": "v" + s.APP_VERSION, "assets": [good]}) is None  # not newer
    evil = dict(good, browser_download_url="https://example.com/CoverglowSetup.exe")
    assert s.pick_update({"tag_name": "v99.0.0", "assets": [evil]}) is None   # other host


def test_downloaded_update_must_match_the_listed_digest():
    import hashlib
    from pathlib import Path
    d = tempfile.mkdtemp()
    src = os.path.join(d, "src.exe")
    open(src, "wb").write(b"installer")
    sha = hashlib.sha256(b"installer").hexdigest()
    upd = {"tag": "v99.0.0", "url": Path(src).as_uri(), "size": 9, "sha256": sha}
    path = s.download_update(upd, os.path.join(d, "out"))
    assert open(path, "rb").read() == b"installer"
    try:
        s.download_update(dict(upd, sha256="0" * 64), os.path.join(d, "bad"))
        raise AssertionError("a file with the wrong digest was accepted")
    except ValueError:
        pass
    assert os.listdir(os.path.join(d, "bad")) == []   # nothing left behind


def test_cached_text_matches_direct_drawing():
    from PIL import Image, ImageChops, ImageDraw
    f = s.TextFont("segoeui.ttf", 13, 1.25)
    for xy, anchor in (((10.3, 12.6), "la"), ((100.5, 30.2), "mm"), ((190.7, 50.4), "rs"),
                       ((1, 1), "lm")):
        a = Image.new("RGBA", (200, 60), (30, 32, 36, 255))
        b = a.copy()
        f.draw(ImageDraw.Draw(a), xy, "Şarkı İçin ğü", (240, 240, 240, 255), anchor)
        f.paste(b, xy, "Şarkı İçin ğü", (240, 240, 240, 255), anchor)
        assert ImageChops.difference(a, b).getbbox() is None, (xy, anchor)


def test_update_check_starts_before_the_window_exists():
    seen = []
    app = SimpleNamespace(_check_update=lambda: seen.append(1),   # no .root yet, as in __init__
                          _recheck_update=lambda: None)
    s.App._recheck_update(app)   # 1.2.7 / 1.2.8 crashed here at startup
    time.sleep(0.2)
    assert seen == [1]


def test_silent_install_keeps_the_folder_and_scope():
    local = r"C:\Users\Ada\AppData\Local"
    mine = r"c:\users\ada\appdata\local\Programs\Coverglow"   # other letter case than LOCALAPPDATA
    per_user = s.installer_args("setup.exe", mine, local)
    assert "/CURRENTUSER" in per_user and "/DIR=" + mine in per_user
    shared = r"C:\Program Files\Coverglow"
    all_users = s.installer_args("setup.exe", shared, local)
    assert "/ALLUSERS" in all_users and "/DIR=" + shared in all_users
    assert all_users[0] == "setup.exe" and "/VERYSILENT" in all_users and "/RELAUNCH=1" in all_users
    assert "/ALLUSERS" in s.installer_args("setup.exe", r"C:\Coverglow", None)   # no LOCALAPPDATA


def test_version_compare_and_installer_in_sync():
    assert s.version_tuple("v1.10.0") > s.version_tuple("1.9.3")
    assert s.version_tuple("v1.4.1") == s.version_tuple(s.APP_VERSION)
    iss = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "Coverglow.iss"),
               encoding="utf-8").read()
    assert f'#define AppVersion "{s.APP_VERSION}"' in iss, "bump AppVersion in Coverglow.iss"


def test_duck_never_ratchets_the_volume_down():
    vol = SimpleNamespace(v=0.8, talk=0.0)
    vol.get, vol.set = (lambda: vol.v), (lambda x: setattr(vol, "v", x))
    vol.peak = lambda names: vol.talk
    cfg = type("C", (dict,), {"save": lambda self: None})(react=False, duck=True, duck_apps=["discord.exe"], duck_level=30)
    app = SimpleNamespace(cfg=cfg, volume=vol, _vol_pending=None, level=0.0, _lvl_lo=None,
                          _duck=None, _duck_fade=None, sleep_fade=None, _alarm_fade=None)
    app._vol_mark = lambda v: s.App._vol_mark(app, v)
    app._duck_restore = lambda: s.App._duck_restore(app)
    tick = lambda now: s.App._audio_tick(app, now, {"ok": True}, True)
    t0 = time.monotonic()
    for _ in range(5):            # talk resumes halfway through every restore fade
        vol.talk = 0.5; tick(t0)
        vol.talk = 0.0; tick(t0 + 1.3); tick(t0 + 1.3 + 0.4)
        t0 = time.monotonic()
    vol.talk = 0.5; tick(t0)
    vol.v *= 0.2                  # Discord's own attenuation lowers it further
    vol.talk = 0.0; tick(t0 + 1.3); tick(time.monotonic() + 1.0)
    assert abs(vol.v - 0.8) < 1e-6 and "vol_restore" not in cfg, vol.v
    vol.talk = 0.5; tick(t0)      # ducked to 0.24, user turns it down with the volume key
    app.vol_val = app.vol_until = None
    s.App._change_volume(app, -0.14)
    vol.talk = 0.0; tick(t0 + 1.3); tick(time.monotonic() + 1.0)
    assert abs(vol.v - 0.1) < 1e-6 and "vol_restore" not in cfg, vol.v


def test_stats_save_keeps_newest_and_skips_missing_artist():
    old = s.STATS_PATH
    s.STATS_PATH = os.path.join(tempfile.mkdtemp(), "stats.json")
    try:
        app = SimpleNamespace(stats={"days": {}}, _stat_t=0.0, _stat_saved=0.0, _heard=None)
        app._stat_day = lambda: s.App._stat_day(app)
        app._save_stats = lambda wait=True: s.App._save_stats(app, wait)
        s.App._stat_tick(app, 1.0, {"ok": True, "title": "Ad", "artist": ""}, True)
        s.App._stat_tick(app, 2.0, {"ok": True, "title": "Song", "artist": "A, B"}, True)
        day = app._stat_day()
        assert day["sec"] == 2.0 and day["artists"] == {"A": 1.0} and day["tracks"] == {"Song\tA": 1.0}, day
        s.App._save_stats(app, False)
        app.stats["last"] = True
        s.App._save_stats(app)
        assert json.load(open(s.STATS_PATH, encoding="utf-8")) == app.stats
    finally:
        s.STATS_PATH = old


def test_lyrics_timing_is_per_song():
    app = SimpleNamespace(cfg={"lyrics_off": {}}, lyrics=s.Lyrics(), _position=lambda: (10.0, 99))
    app._lyric_off = lambda: s.App._lyric_off(app)
    app._set = app.cfg.__setitem__
    app.lyrics.synced, app.lyrics._lines = True, [(0.0, "a"), (10.0, "b")]
    app.lyrics.key = ("Song", "Artist")
    assert s.App._lyric_index(app) == 1
    s.App._shift_lyrics(app, 0.25); s.App._shift_lyrics(app, 0.25)
    assert app.cfg["lyrics_off"] == {"Song\tArtist": 0.5} and s.App._lyric_index(app) == 0
    app.lyrics.key = ("Other", "Artist")
    assert s.App._lyric_index(app) == 1
    app.lyrics.key = ("Song", "Artist")
    s.App._shift_lyrics(app, 0)
    assert app.cfg["lyrics_off"] == {}


def test_playlists_load_all_pages():
    web = s.SpotifyWeb({})
    web.cfg.update(client_id="x", refresh_token="x", scopes="playlist-read-private")
    pages = {0: {"items": [None, {"name": "A", "uri": "u1", "images": None, "owner": None, "tracks": {"total": 3}}],
                 "next": "more"},
             50: {"items": [{"name": "B", "uri": "u2", "images": [{"url": "i"}], "items": {"total": 0}}]}}
    web._api = lambda path: pages[int(path.rsplit("=", 1)[1])]
    web._fetch_playlists()
    assert [(p["name"], p["n"], p["url"]) for p in web.playlists] == [("A", 3, None), ("B", 0, "i")]
    web._api = lambda path: 1 / 0
    web._fetch_playlists()
    assert web.playlists_err and len(web.playlists) == 2   # an error keeps the old list


def test_late_cover_is_picked_up():
    import asyncio
    now = SimpleNamespace(title="Song", artist="A", album_title="", thumbnail=None)

    async def props():
        return now
    sess = SimpleNamespace(
        try_get_media_properties_async=props,
        get_playback_info=lambda: SimpleNamespace(auto_repeat_mode=0, is_shuffle_active=False,
                                                  playback_status=s.PlaybackStatus.PLAYING),
        get_timeline_properties=lambda: SimpleNamespace(position=0, end_time=0, last_updated_time=None))
    reads = []

    async def read(thumb):
        reads.append(thumb)
        return thumb
    w = SimpleNamespace(manager=1, lock=threading.Lock(), state={"ok": False}, _last_track=None,
                        _pick_session=lambda: sess, _read_thumb=read)
    poll = lambda: (asyncio.run(s.MediaWorker._poll_once(w)), s.MediaWorker.snapshot(w))[1]
    assert poll()["art_changed"]                       # new track, no cover yet
    assert not poll()["art_changed"]
    now.thumbnail = b"jpg"
    st = poll()
    assert st["art"] == b"jpg" and st["art_changed"]   # it came late
    n = len(reads)
    st = poll()
    assert st["art"] == b"jpg" and not st["art_changed"] and len(reads) == n


def test_late_cover_fills_the_history_row():
    from PIL import Image
    app = SimpleNamespace(history=[], art_src=None, HISTORY_MAX=50,
                          HISTORY_PATH=os.path.join(tempfile.mkdtemp(), "h.json"))
    st = {"title": "Song", "artist": "A"}
    s.App._add_history(app, st)
    assert app.history[0]["art"] is None
    app.art_src = Image.new("RGB", (10, 10))
    s.App._add_history(app, st)
    assert len(app.history) == 1 and app.history[0]["art"]


def test_toast_over_a_game_only_takes_clicks_on_next():
    style = [s.WS_EX_TRANSPARENT]
    old = s.user32, s.visible_cursor
    s.user32 = SimpleNamespace(GetWindowLongPtrW=lambda h, i: style[0],
                               SetWindowLongPtrW=lambda h, i, v: style.__setitem__(0, v))
    try:
        t = SimpleNamespace(fs=True, _track=True, _pos=(100, 100), hwnd=1, TW=340, TH=88,
                            app=SimpleNamespace(S=1.0))
        for pt, through in (((420, 140), False), ((200, 140), True), ((420, 300), True), (None, True)):
            s.visible_cursor = lambda: pt
            assert s.Toast._pass_clicks(t) is not through
            assert bool(style[0] & s.WS_EX_TRANSPARENT) is through, pt
    finally:
        s.user32, s.visible_cursor = old


def _cfg(**kw):
    return type("C", (dict,), {"save": lambda self: None})(**kw)


def test_sleep_timer_while_ducked_restores_the_real_volume():
    vol = SimpleNamespace(v=0.24)   # Discord ducking took it from 0.8 to 0.24
    vol.get, vol.set = (lambda: vol.v), (lambda x: setattr(vol, "v", x))
    later = []
    app = SimpleNamespace(cfg=_cfg(vol_restore=0.8), volume=vol, sleep_end=100.0, sleep_fade=None,
                          sleep_choice=15, st={}, base_key=None,
                          root=SimpleNamespace(after=lambda ms, fn: later.append(fn)))
    app._vol_mark = lambda v: s.App._vol_mark(app, v)
    app._finish_sleep = lambda: s.App._finish_sleep(app)
    s.App._sleep_tick(app, 81.0, True)
    assert vol.v <= 0.24, "the fade-out must not get louder first"
    s.App._sleep_tick(app, 99.0, True)
    assert vol.v < 0.1
    s.App._sleep_tick(app, 100.0, True)
    later[0]()
    assert vol.v == 0.8 and "vol_restore" not in app.cfg, vol.v


def test_volume_key_during_a_duck_restore_forgets_the_old_volume():
    vol = SimpleNamespace(v=0.4)
    vol.get, vol.set = (lambda: vol.v), (lambda x: (setattr(vol, "v", x), x)[1])
    app = SimpleNamespace(cfg=_cfg(vol_restore=0.8), volume=vol, _duck=None,
                          _duck_fade={"from": 0.24, "to": 0.8, "t0": 0})
    app._vol_mark = lambda v: s.App._vol_mark(app, v)
    s.App._change_volume(app, -0.1)
    assert "vol_restore" not in app.cfg   # else the next start / sleep timer brings 0.8 back


def _locked(path, times):
    """open() that fails with 'file in use' the first `times` times for path."""
    left = [times]

    def fake(p, *a, **k):
        if str(p) == path and left[0] > 0:
            left[0] -= 1
            raise PermissionError(13, "locked")
        return open(p, *a, **k)
    return fake


def test_a_locked_stats_file_is_retried_and_never_overwritten():
    old = s.STATS_PATH
    s.STATS_PATH = os.path.join(tempfile.mkdtemp(), "stats.json")
    data = {"days": {"2025-01-01": {"sec": 99}}}
    json.dump(data, open(s.STATS_PATH, "w"))
    try:
        s.open = _locked(s.STATS_PATH, 2)       # locked for a moment
        assert s.App._load_stats(SimpleNamespace()) == data
        s.LOCK_WAIT = 0.1
        s.open = _locked(s.STATS_PATH, 10 ** 9)  # locked the whole time
        app = SimpleNamespace(stats=s.App._load_stats(SimpleNamespace()))
        del s.open
        s.App._save_stats(app)
        assert json.load(open(s.STATS_PATH)) == data
        assert os.listdir(os.path.dirname(s.STATS_PATH)) == ["stats.json"]
    finally:
        vars(s).pop("open", None)
        s.STATS_PATH = old


def test_second_import_keeps_the_days_of_the_first():
    d = tempfile.mkdtemp()
    s.STATS_IMPORT_PATH = os.path.join(d, "stats_import.json")

    def rec(ts, title, artist, ms=200000):
        return {"ts": ts, "ms_played": ms, "master_metadata_track_name": title,
                "master_metadata_album_artist_name": artist}
    p1, p2 = os.path.join(d, "a.json"), os.path.join(d, "b.json")
    json.dump([rec("2015-06-01T12:00:00Z", "Old", "Ancient"), rec("2025-06-01T12:00:00Z", "Both", "B"),
               rec("2025-06-01T12:30:00Z", "Both", "B")], open(p1, "w"))
    json.dump([rec("2025-06-01T12:00:00Z", "Both", "B"), rec("2025-06-02T12:00:00Z", "New", "N")],
              open(p2, "w"))
    s.import_spotify_history([p1])
    first = s.load_imported_history()
    s.import_spotify_history([p2])
    both = s.load_imported_history()
    assert sorted(both) == ["2015-06-01", "2025-06-01", "2025-06-02"], sorted(both)
    assert both["2015-06-01"] == first["2015-06-01"]
    assert both["2025-06-01"]["sec"] == 400.0      # the fuller version of a shared day
    assert both["2025-06-02"]["tracks"] == {"New\tN": 200.0}


def test_saved_position_on_a_second_monitor_is_kept():
    mons = {1: (0, 0, 1920, 1080), 2: (1920, 0, 3840, 1080), 3: (-1280, 0, 0, 1024)}

    def from_rect(r, flag):
        r = r._obj
        for k, (a, b, c, d) in mons.items():
            if r.left < c and r.right > a and r.top < d and r.bottom > b:
                return k
        return 1 if flag else None

    def info(h, mi):
        for rc in (mi._obj.rcMonitor, mi._obj.rcWork):
            rc.left, rc.top, rc.right, rc.bottom = mons[h]
        return 1
    old = s.user32
    s.user32 = SimpleNamespace(MonitorFromRect=from_rect, GetMonitorInfoW=info)
    try:
        for pos in ((100, 100), (2500, 200), (-1000, 50)):
            assert s.keep_visible(*pos, 380, 80, 30) == pos
        del mons[2]                              # monitor unplugged
        x, y = s.keep_visible(2500, 200, 380, 80, 30)
        assert 0 <= x <= 1920 - 380 and y == 200, (x, y)
    finally:
        s.user32 = old


def test_closing_the_menu_frees_its_drawing_memory():
    import ctypes
    k32, u32 = ctypes.windll.kernel32, ctypes.windll.user32
    k32.GetCurrentProcess.restype = ctypes.c_void_p
    count = lambda: u32.GetGuiResources(ctypes.c_void_p(k32.GetCurrentProcess()), 0)
    before = count()
    for _ in range(20):
        m = SimpleNamespace(_closing=False, _jobs=set(), top=SimpleNamespace(destroy=lambda: None),
                            surface=s.LayeredSurface(None, 50, 50))
        s.MenuPanel.close(m)
    assert count() - before < 5, f"{count() - before} GDI objects left"


def _http_error(code, **headers):
    import io
    return urllib.error.HTTPError("u", code, "x", {k.replace("_", "-"): v for k, v in headers.items()},
                                  io.BytesIO(b""))


def _raise(e):
    raise e


def test_one_refused_like_check_keeps_the_permissions():
    web = s.SpotifyWeb({"scopes": s.SCOPES})
    web._library = lambda tid, m: _raise(_http_error(403))
    web._check_liked("t")
    assert web.has_library and web.has_playlists and web.has_control


def test_rate_limit_stops_all_requests_without_sleeping():
    web = s.SpotifyWeb({"scopes": s.SCOPES})
    web._ensure_token, web.access = (lambda: None), "a"
    sent = []
    old = s.http_read, s.time.sleep
    s.http_read = lambda req, **k: (sent.append(req.full_url), _raise(_http_error(429, Retry_After="3600")))
    slept, me = [], threading.get_ident()
    s.time.sleep = lambda x: slept.append(x) if threading.get_ident() == me else old[1](x)
    try:
        web._fetch()
        assert web.snapshot()[2] == ("err_http", {"code": 429})
        version = web.version
        web._fetch()
        web._fetch_playlists()
        assert len(sent) == 1 and not slept, (sent, slept)
        assert web.version <= version + 1        # no redraw on every poll while blocked
        web.cfg.update(client_id="c", refresh_token="r")
        web._pl_next = 0.0
        web._fetch_playlists = lambda: sent.append("playlists")
        web.load_playlists()
        old[1](0.1)
        assert len(sent) == 1
    finally:
        s.http_read, s.time.sleep = old


def test_a_play_counts_after_30_seconds_like_the_import():
    app = SimpleNamespace(stats={"days": {}}, _stat_t=0.0, _stat_saved=1e9, _heard=None)
    app._stat_day = lambda: s.App._stat_day(app)
    now = [0.0]

    def listen(title, sec):
        for _ in range(sec):
            now[0] += 1
            s.App._stat_tick(app, now[0], {"ok": True, "title": title, "artist": "A"}, True)
    listen("Skipped", 10)
    assert app._stat_day()["plays"] == 0
    listen("Heard", 100)
    listen("Skipped", 29)
    day = app._stat_day()
    assert day["plays"] == 1 and day["counts"] == {"Heard\tA": 1}, day


def test_update_without_a_digest_is_not_offered():
    a = {"name": "CoverglowSetup.exe", "size": 3,
         "browser_download_url": s.UPDATE_PREFIX + "v99.0.0/CoverglowSetup.exe"}
    assert s.pick_update({"tag_name": "v99.0.0", "assets": [a]}) is None


def test_second_connect_click_replaces_the_first_login():
    open_now, most, urls = [0], [0], []

    class Server:
        def __init__(self, addr, handler):
            open_now[0] += 1
            most[0] = max(most[0], open_now[0])

        def handle_request(self):
            time.sleep(0.01)

        def server_close(self):
            open_now[0] -= 1
    web = s.SpotifyWeb(_cfg())
    old = s.HTTPServer, s.webbrowser.open
    s.HTTPServer, s.webbrowser.open = Server, urls.append
    try:
        web.start_auth("first-client")
        time.sleep(0.1)
        web.start_auth("second-client")
        time.sleep(0.2)
        assert most[0] == 1 and open_now[0] == 1, (most, open_now)
        assert len(urls) == 2 and "second-client" in urls[1]
        assert web.auth_status == s.T("auth_wait") and not web.auth_error
    finally:
        web._auth_try = -1        # ends the waiting login
        time.sleep(0.1)
        s.HTTPServer, s.webbrowser.open = old


def test_thousands_separator_follows_the_language():
    old = s.LANG
    try:
        s.LANG = "en"
        assert s.fmt_dur(6170 * 3600) == "6,170h"
        s.LANG = "tr"
        assert s.fmt_dur(6170 * 3600) == "6.170 sa"
    finally:
        s.LANG = old


def test_share_card_says_copied_only_if_it_was():
    said = []
    app = SimpleNamespace(_view=lambda: {"title": "Song", "artist": "A"}, art_src=None,
                          pal=s.build_scheme(s.DEFAULT_SEED, False),
                          toast=SimpleNamespace(show_message=lambda icon, text: said.append(text)))
    old = s.copy_image_to_clipboard, os.environ["USERPROFILE"]
    os.environ["USERPROFILE"] = tempfile.mkdtemp()   # the card is also saved to Pictures
    try:
        for ok in (True, False):
            s.copy_image_to_clipboard = lambda img: ok
            s.App._share_card(app)
    finally:
        s.copy_image_to_clipboard, os.environ["USERPROFILE"] = old
    assert said[0] == s.T("sh_card_ok") and said[1] != said[0], said


def test_volume_stays_down_until_the_pause_after_a_sleep_fade():
    vol = SimpleNamespace(v=0.8, talk=0.5)
    vol.get, vol.set = (lambda: vol.v), (lambda x: setattr(vol, "v", x))
    vol.peak = lambda names: vol.talk
    later = []
    t0 = time.monotonic()
    app = SimpleNamespace(cfg=_cfg(react=False, duck=True, duck_apps=["discord.exe"], duck_level=30),
                          volume=vol, _vol_pending=None, level=0.0, _lvl_lo=None, _duck=None,
                          _duck_fade=None, _alarm_fade=None, sleep_fade=None, sleep_end=t0 + 21,
                          sleep_choice=15, st={}, base_key=None,
                          root=SimpleNamespace(after=lambda ms, fn: later.append(fn)))
    app._vol_mark = lambda v: s.App._vol_mark(app, v)
    app._duck_restore = lambda: s.App._duck_restore(app)
    app._finish_sleep = lambda: s.App._finish_sleep(app)
    for i in range(110):                      # 22 s of ticks; the talk ends during the fade
        now = t0 + i * 0.2
        vol.talk = 0.5 if i < 25 else 0.0
        s.App._audio_tick(app, now, {"ok": True}, True)
        s.App._sleep_tick(app, now, True)
    assert len(later) == 1 and vol.v < 0.05, vol.v   # Spotify may not have paused yet
    later[0]()
    assert vol.v == 0.8


def test_imported_data_can_be_deleted():
    from tkinter import messagebox
    s.STATS_IMPORT_PATH = os.path.join(tempfile.mkdtemp(), "stats_import.json")
    open(s.STATS_IMPORT_PATH, "w").write("{}")
    app = SimpleNamespace(imported={"2020-01-01": {"sec": 5}}, import_ver=1, base_key=1, root=None)
    app._index_imported = lambda: s.App._index_imported(app)
    old = messagebox.askyesno
    try:
        messagebox.askyesno = lambda *a, **k: False
        s.App._delete_import(app)
        assert app.imported and os.path.exists(s.STATS_IMPORT_PATH)
        messagebox.askyesno = lambda *a, **k: True
        s.App._delete_import(app)
        assert app.imported == {} and app.import_ver == 2 and not os.path.exists(s.STATS_IMPORT_PATH)
    finally:
        messagebox.askyesno = old


def test_unread_settings_do_not_turn_on_autostart():
    calls = []
    app = SimpleNamespace(cfg={"startup": True}, _set_startup=calls.append)
    old = s.FROZEN
    s.FROZEN = True
    try:
        s._unread.add(s.CONFIG_PATH)          # "startup" is only the default here
        s.App._refresh_startup(app)
        assert calls == []
        s._unread.discard(s.CONFIG_PATH)
        s.App._refresh_startup(app)
        assert calls == [True]
    finally:
        s.FROZEN = old
        s._unread.discard(s.CONFIG_PATH)


class _Resp:
    """Fake urlopen() reply."""
    def __init__(self, body, headers=None):
        self.body, self.headers = body, headers or {}

    def read(self):
        return self.body

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


def _fake_urlopen(reply, seen=None):
    def urlopen(req, timeout=None):
        if seen is not None:
            seen.append(req)
        return reply() if callable(reply) else reply
    return urlopen


def test_downloads_are_counted():
    old = s.urllib.request.urlopen
    try:
        s.urllib.request.urlopen = _fake_urlopen(_Resp(b"x" * 1000))
        s.NET.update(wire=0, body=0, n=0)
        s.http_read("https://x")
        s.http_read("https://x")
        assert s.NET == {"wire": 2000, "body": 2000, "n": 2}, s.NET
        assert s.net_report(time.monotonic()) is None   # less than an hour since the last one
        line = s.net_report(time.monotonic() + 3601)
        assert "MB" in line and "2 requests" in line, line
        assert s.NET["n"] == 0
    finally:
        s.urllib.request.urlopen = old


def test_replies_are_asked_compressed_and_unpacked():
    import gzip
    plain = b'{"a":1}' * 200
    seen, old = [], s.urllib.request.urlopen
    try:
        s.urllib.request.urlopen = _fake_urlopen(
            _Resp(gzip.compress(plain), {"Content-Encoding": "gzip"}), seen)
        s.NET.update(wire=0, body=0, n=0)
        assert s.http_read("https://x") == plain
        assert seen[0].get_header("Accept-encoding") == "gzip"
        assert s.NET["wire"] < s.NET["body"] == len(plain), s.NET
        req = s.urllib.request.Request("https://y", headers={"User-Agent": "UA"})
        assert s.http_read(req) == plain
        assert seen[1].get_header("User-agent") == "UA" and seen[1].get_header("Accept-encoding") == "gzip"
    finally:
        s.urllib.request.urlopen = old


def test_uncompressed_replies_still_work():
    old = s.urllib.request.urlopen
    try:
        s.urllib.request.urlopen = _fake_urlopen(_Resp(b"plain"))
        assert s.http_read("https://x") == b"plain"
    finally:
        s.urllib.request.urlopen = old


def test_gzip_error_body_does_not_crash_like_check():
    import gzip
    import io
    err = urllib.error.HTTPError("u", 403, "x", {"Content-Encoding": "gzip"},
                                 io.BytesIO(gzip.compress(b'{"error": "no"}')))
    web = s.SpotifyWeb({"scopes": s.SCOPES})
    web._library = lambda tid, m: _raise(err)
    web._check_liked("t")
    assert web.has_library and web.liked.get("t") is None


def test_queue_is_checked_rarely_unless_shown():
    assert s.poll_interval(True, True, 0) == 8
    assert s.poll_interval(True, False, 0) == 30   # likes made in the Spotify app show within ~30 s
    assert s.poll_interval(False, True, 0) == 60
    assert s.poll_interval(True, True, 1) == 16
    assert s.poll_interval(True, True, 2) == 32
    assert s.poll_interval(True, True, 5) == 60
    assert s.poll_interval(False, False, 9) == 60


def _png(color=(200, 30, 30)):
    import io
    b = io.BytesIO()
    s.Image.new("RGB", (8, 8), color).save(b, "PNG")
    return b.getvalue()


def test_cover_is_downloaded_once():
    s.CACHE_DIR = tempfile.mkdtemp()
    calls, old = [], s.http_read
    s.http_read = lambda url, timeout=15, **k: (calls.append(url), _png())[1]
    try:
        web = s.SpotifyWeb({})
        web._thumb("https://i.scdn.co/a")
        web.thumbs.clear()
        web._thumb("https://i.scdn.co/a")
        assert len(calls) == 1, calls
        assert web.thumbs["https://i.scdn.co/a"].getpixel((0, 0)) == (200, 30, 30)
    finally:
        s.http_read = old


def test_broken_or_unwritable_cover_cache_falls_back():
    s.CACHE_DIR = tempfile.mkdtemp()
    calls, old = [], s.http_read
    s.http_read = lambda url, timeout=15, **k: (calls.append(url), _png())[1]
    try:
        web = s.SpotifyWeb({})
        path = s.cache_file("covers", "https://i.scdn.co/b")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        open(path, "wb").write(b"half a jpg")
        web._thumb("https://i.scdn.co/b")
        assert len(calls) == 1 and web.thumbs["https://i.scdn.co/b"] is not None
        assert open(path, "rb").read() == _png()   # replaced with the good copy
        blocker = os.path.join(tempfile.mkdtemp(), "file")
        open(blocker, "w").write("x")
        s.CACHE_DIR = blocker                       # folder can't be made: still works
        web._thumb("https://i.scdn.co/c")
        assert web.thumbs["https://i.scdn.co/c"] is not None
    finally:
        s.http_read = old


def test_cache_keeps_only_the_newest_files():
    s.CACHE_DIR = tempfile.mkdtemp()
    for i in range(5):
        p = s.cache_file("covers", str(i))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, "w").write("x")
        os.utime(p, (1000 + i, 1000 + i))
    s.cache_trim("covers", 3)
    left = sorted(os.listdir(os.path.dirname(s.cache_file("covers", "0"))))
    assert left == sorted(os.path.basename(s.cache_file("covers", str(i))) for i in (2, 3, 4))


_LOGGED_IN = {"client_id": "c", "refresh_token": "fake"}


def test_saved_queue_shows_at_startup_until_a_fetch_works():
    s.CACHE_DIR = tempfile.mkdtemp()
    items = [{"id": "1", "name": "Old song", "sub": "A", "url": None, "dur": 100.0}]
    s.SpotifyWeb(dict(_LOGGED_IN))._set(items, None)
    web = s.SpotifyWeb(dict(_LOGGED_IN))
    assert web.queue == items and web.stale is True
    new = {"currently_playing": {"name": "Now", "id": "n"},
           "queue": [{"id": "2", "name": "New song", "artists": [{"name": "B"}], "duration_ms": 1000}]}
    web._api = lambda path, *a, **k: new
    web._fetch()
    assert [q["name"] for q in web.queue] == ["New song"] and web.stale is False
    assert s.SpotifyWeb({}).queue is None          # not logged in: nothing shown from disk


def test_saved_playlists_show_at_startup():
    s.CACHE_DIR = tempfile.mkdtemp()
    web = s.SpotifyWeb(dict(_LOGGED_IN))
    web._api = lambda path, *a, **k: {"items": [{"name": "Mix", "uri": "spotify:playlist:1"}]}
    web._fetch_playlists()
    assert [p["name"] for p in s.SpotifyWeb(dict(_LOGGED_IN)).playlists] == ["Mix"]


def test_lyrics_come_from_disk_without_internet():
    s.CACHE_DIR = tempfile.mkdtemp()
    ly = s.Lyrics()
    ly._get = lambda path, params: {"syncedLyrics": "[00:01.00]Hello\n[00:02.50]World"}
    ly.key = ("T", "A")
    ly._fetch(("T", "A"), None, None)
    offline = s.Lyrics()
    offline._get = lambda path, params: _raise(urllib.error.URLError("down"))
    offline.request("T", "A", None, None)
    assert offline.state == "ok" and offline.lines() == [(1.0, "Hello"), (2.5, "World")]
    ly.key = ("X", "A")
    ly._get = lambda path, params: _raise(urllib.error.URLError("down"))
    ly._fetch(("X", "A"), None, None)              # errors are never saved
    assert not os.path.exists(s.cache_file("lyrics", "X\tA"))


def test_cache_names_are_safe():
    name = os.path.basename(s.cache_file("lyrics", 'a/b:c?"d'))
    assert all(c in "0123456789abcdef" for c in name), name


def test_half_written_queue_cache_is_ignored():
    s.CACHE_DIR = tempfile.mkdtemp()
    open(os.path.join(s.CACHE_DIR, "queue.json"), "w").write('[{"id": "1", "na')
    web = s.SpotifyWeb(dict(_LOGGED_IN))
    assert web.queue is None and web.stale is False


def test_offline_is_known_from_drops_and_saved_lists():
    web = s.SpotifyWeb({})
    assert web.offline is False
    web.net_down = True
    assert web.offline is True
    web.net_down, web.stale = False, True
    assert web.offline is True


def test_lyrics_say_offline_on_a_dropped_connection_and_try_again():
    s.CACHE_DIR = tempfile.mkdtemp()
    ly = s.Lyrics()
    ly._get = lambda path, params: _raise(urllib.error.URLError(OSError("getaddrinfo failed")))
    ly.key = ("T", "A")
    ly._fetch(("T", "A"), None, None)
    assert ly.state == "offline", ly.state
    ly.retry_at = 0
    ly._get = lambda path, params: {"plainLyrics": "la"}
    ly.request("T", "A", None, None)
    time.sleep(0.3)
    assert ly.state == "ok", ly.state
    ly._get = lambda path, params: _raise(ValueError("bad json"))
    ly.key = ("U", "A")
    ly._fetch(("U", "A"), None, None)
    assert ly.state == "err"               # a real error still says so


def test_closing_the_menu_cancels_its_timers():
    import inspect
    import tkinter as tk
    root = tk.Tk()
    root.withdraw()
    try:
        m = SimpleNamespace(_closing=False, _jobs=set(), top=tk.Toplevel(root),
                            surface=SimpleNamespace(close=lambda: None))
        s.MenuPanel._after(m, 5000, lambda: None)
        s.MenuPanel._after(m, 5000, lambda: None)
        s.MenuPanel.close(m)
        assert not set(m._jobs) & set(root.tk.call("after", "info")), "menu timers still pending"
    finally:
        root.destroy()
    # every timer of the menu goes through _after (destroy() leaves bare after() timers running,
    # and a later widget can be called by one of them: "PillButton ... missing '_e'")
    src = inspect.getsource(s.MenuPanel).replace("def _after", "")
    assert ".after(" not in src.replace("self.top.after(ms", ""), "a menu timer bypasses _after"


def test_one_media_error_does_not_show_spotify_closed():
    import asyncio
    results = [OSError("RPC"), None, OSError("RPC"), OSError("RPC"), None,
               OSError("RPC"), OSError("RPC"), OSError("RPC")]
    seen = []

    async def poll_once():
        if not results:
            raise asyncio.CancelledError
        seen.append(dict(m.state))
        r = results.pop(0)
        if r:
            raise r
        m.state = {"ok": True, "title": "A"}

    async def run():
        m._wake = asyncio.Event()
        try:
            await s.MediaWorker._poll_forever(m)
        except asyncio.CancelledError:
            pass

    m = SimpleNamespace(lock=threading.Lock(), state={"ok": True, "title": "A"}, manager=None,
                        fast_until=float("inf"), _fails=0, _poll_once=poll_once)
    asyncio.run(run())
    assert all(x.get("ok") for x in seen), seen        # one or two errors in a row: no "closed"
    assert m.state == {"ok": False}                    # three in a row: Spotify is really gone


def test_cache_folder_is_ignored_by_git():
    lines = open(os.path.join(os.path.dirname(os.path.abspath(s.__file__)), ".gitignore"),
                 encoding="utf-8").read().split()
    assert "cache/" in lines


def test_a_row_of_the_saved_queue_does_not_skip():
    sent, later = [], []
    web = s.SpotifyWeb({})
    web.queue = [{"id": "1", "name": "Old", "sub": "A", "url": None, "dur": 10.0}]
    web.stale = True
    app = SimpleNamespace(st={"ok": True}, web=web, pending=None,
                          media=SimpleNamespace(command=lambda *a: sent.append(a)),
                          root=SimpleNamespace(after=lambda ms, fn: later.append(fn)))
    s.App._action(app, "q0")
    assert sent == [] and app.pending is None   # yesterday's list: Spotify's real queue differs
    assert web.wake.is_set()                     # but ask for the real one now


def test_no_lyrics_is_not_kept_on_disk():
    s.CACHE_DIR = tempfile.mkdtemp()
    ly = s.Lyrics()
    ly._get = lambda path, params: _raise(_http_error(404)) if path == "/get" else []
    ly.key = ("New", "A")
    ly._fetch(("New", "A"), None, None)
    assert ly.state == "none"
    assert not os.path.exists(s.cache_file("lyrics", "New\tA"))   # lrclib may add them later


def test_one_cover_is_downloaded_once_for_a_whole_album():
    s.CACHE_DIR = tempfile.mkdtemp()
    calls, old = [], s.http_read

    def slow(url, timeout=15, **k):   # slow enough that parallel downloads overlap
        calls.append(url)
        time.sleep(0.05)
        return _png()
    s.http_read = slow
    try:
        web = s.SpotifyWeb({})
        web._load_thumbs(["https://i.scdn.co/album"] * 6)
        assert len(calls) == 1, calls
    finally:
        s.http_read = old


def test_a_cover_in_use_stays_in_the_cache():
    s.CACHE_DIR = tempfile.mkdtemp()
    old = s.http_read
    s.http_read = lambda url, timeout=15, **k: _png()
    try:
        web = s.SpotifyWeb({})
        web._thumb("https://i.scdn.co/fav")
        path = s.cache_file("covers", "https://i.scdn.co/fav")
        os.utime(path, (1000, 1000))   # written long ago
        web.thumbs.clear()
        web._thumb("https://i.scdn.co/fav")   # read from the cache
        assert os.path.getmtime(path) > 1000, "a read must count as use for cache_trim"
    finally:
        s.http_read = old


def test_a_song_on_repeat_counts_every_play():
    app = SimpleNamespace(stats={"days": {}}, _stat_t=0.0, _stat_saved=1e9, _heard=None)
    app._stat_day = lambda: s.App._stat_day(app)
    now = [0.0]
    for _play in range(3):           # repeat one: the same song 3 times, 100 s each
        for pos in range(100):
            now[0] += 1
            s.App._stat_tick(app, now[0], {"ok": True, "title": "Loop", "artist": "A"}, True, pos)
    for pos in range(100, 160):      # playing on without a jump back is the same play
        now[0] += 1
        s.App._stat_tick(app, now[0], {"ok": True, "title": "Loop", "artist": "A"}, True, pos)
    assert app._stat_day()["counts"] == {"Loop\tA": 3}, app._stat_day()["counts"]


def test_the_same_error_is_logged_once_a_minute():
    lines, old_log, old_mono, now = [], s.log, s.time.monotonic, [1000.0]
    s.log = lambda *a: lines.append(a)
    s.time.monotonic = lambda: now[0]
    try:
        def boom():
            try:
                1 / 0
            except ZeroDivisionError as e:
                return type(e), e, e.__traceback__
        exc = boom()
        s.log_error(*exc)
        s.log_error(*exc)            # the redraw hits the same bug every frame
        assert len(lines) == 1, lines
        now[0] += 61
        s.log_error(*exc)            # still there a minute later: said again
        try:
            [][1]
        except IndexError as e:
            s.log_error(type(e), e, e.__traceback__)   # a different error is always logged
        assert len(lines) == 3, lines
    finally:
        s.log, s.time.monotonic = old_log, old_mono


def test_closing_history_cancels_its_pending_search():
    cancelled = []
    dlg = object.__new__(s.HistoryDialog)
    dlg.app = SimpleNamespace(_hidx=None)
    dlg.top = SimpleNamespace(after_cancel=cancelled.append, destroy=lambda: None)
    dlg._job = "after#7"
    dlg.close()
    assert cancelled == ["after#7"]


def test_a_failed_recap_save_says_so():
    import tkinter.filedialog as fd
    texts, old = [], fd.asksaveasfilename

    def denied(path):
        raise PermissionError(13, "Access is denied")
    w = object.__new__(s.RecapWindow)
    w.top = None
    w.img = SimpleNamespace(save=denied)
    w.status = SimpleNamespace(config=lambda text: texts.append(text))
    fd.asksaveasfilename = lambda **k: "C:/Program Files/spotify-2026.png"
    try:
        s.RecapWindow._save(w, 2026)
    finally:
        fd.asksaveasfilename = old
    assert texts and "denied" in texts[-1], texts


def test_two_plays_in_the_same_minute_are_both_imported():
    d = tempfile.mkdtemp()
    ext = [{"ts": "2025-06-01T12:00:10Z", "ms_played": 8000,      # skipped after 8 s...
            "master_metadata_track_name": "Song", "master_metadata_album_artist_name": "Artist"},
           {"ts": "2025-06-01T12:00:50Z", "ms_played": 40000,     # ...then played again
            "master_metadata_track_name": "Song", "master_metadata_album_artist_name": "Artist"}]
    p = os.path.join(d, "a.json")
    json.dump(ext, open(p, "w", encoding="utf-8"))
    s.STATS_IMPORT_PATH = os.path.join(d, "stats_import.json")
    assert s.import_spotify_history([p])["n"] == 2


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
