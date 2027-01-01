"""The Python app (1.4.1, the last one) as the comparison tools need it: taken from git, since it is not
in the folder any more."""
import os
import shutil
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
COMMIT = "9938df7"   # also the branch python-1.4

# where 2.0 differs on purpose
CHANGES = {
    # English writes 80%, not %80
    b'f"%{v}"': b'pct(v)',
    b'f"%{round(value * 100)}"': b'pct(round(value * 100))',
    b"""f' \xc2\xb7 %{c["opacity"]}'""": b"""' \xc2\xb7 ' + pct(c["opacity"])""",
    b"""f'%{c["duck_level"]}'""": b"""pct(c["duck_level"])""",
    # Hebrew, Arabic, Georgian and Armenian letters in every design
    b'"seguiemj.ttf", "emoji"),  # emoji\n': b'"seguiemj.ttf", "emoji"),\n    ("segoeui.ttf", "seguisb.ttf", "other"),\n',
    # an accent the letter's font doesn't have comes from another font
    b"            if out and unicodedata.combining(ch):": b"""            if out and unicodedata.combining(ch) and cp in (
                    pcov if out[-1][0] < 0 else font_coverage(FALLBACK_FONTS[out[-1][0]][bool(self.bold)])):""",
    # changing the volume ends the alarm
    b'        self._duck and self._duck.update(orig=None)\n': b'''        self._duck and self._duck.update(orig=None)
        if self._alarm_fade and self._alarm_fade["t0"] is not None:
            self._alarm_fade = None
            self._vol_mark(None)
''',
    # a song's toast: the text is on this colour
    b"""T("playing"), font=F["status"],
               fill=readable(P["primary"], P["surface"],""": b"""T("playing"), font=F["status"],
               fill=readable(P["primary"], P["surface_high"],""",
    # two more settings for the song's toast
    '"mh_toast": "Şarkı bildirimi",'.encode(): '"mh_toast": "Şarkı bildirimi", "m_tgames": "Oyunlarda göster", "m_tnext": "Sıradaki şarkıyı önceden göster",'.encode(),
    b'"mh_toast": "Song notification",': b'"mh_toast": "Song notification", "m_tgames": "Show in games", "m_tnext": "Show the next song early",',
    b"""                 "set": lambda v: app._set("notify", v)},
""": b"""                 "set": lambda v: app._set("notify", v)},
                {"t": "toggle", "id": "t_tgames", "label": T("m_tgames"), "on": c["toast_games"], "disabled": not c["notify"]},
                {"t": "toggle", "id": "t_tnext", "label": T("m_tnext"), "on": c["toast_next"], "disabled": not (c["notify"] and app.web.connected)},
""",
    # two more languages to choose
    b"""                     "do": lambda: app._set_lang("en")}]
""": """                     "do": lambda: app._set_lang("en")},
                    {"t": "radio", "id": "r_es", "label": "Español", "on": False, "do": None},
                    {"t": "radio", "id": "r_pl", "label": "Polski", "on": False, "do": None}]
""".encode(),
    # the sleep timer can wait for the end of the song
    '"sleep_off": "Kapalı",'.encode(): '"sleep_off": "Kapalı", "sleep_song": "Bu şarkı bitince",'.encode(),
    b'"sleep_off": "Off",': b'"sleep_off": "Off", "sleep_song": "End of this song",',
    b"""            mins = app._sleep_minutes()
            if mins:
                out.append(""": b"""            out.insert(-5, {"t": "radio", "id": "r_slsong", "label": T("sleep_song"), "on": False, "do": None})
            mins = app._sleep_minutes()
            if mins:
                out.append(""",
    # shortcuts can be changed
    '"hk_play": "Oynat / duraklat",'.encode(): '"hk_play": "Oynat / duraklat", "hk_hint": "Ctrl veya Alt + harf, sayı, ok ya da F tuşu", "hk_reset": "Varsayılana dön",'.encode(),
    b'"hk_play": "Play / pause",': b'"hk_play": "Play / pause", "hk_hint": "Ctrl or Alt + letter, number, arrow or F key", "hk_reset": "Reset to default",',
    b"""[{"t": "info", "label": T(key), "value": keys} for *_x, keys, key in HOTKEYS]""":
        b"""[{"t": "action", "id": "a_" + key, "label": T(key), "value": keys, "keys": True, "disabled": not c["hotkeys"], "do": None}
                 for *_x, keys, key in HOTKEYS] + [
                {"t": "info", "label": T("hk_hint")},
                {"t": "action", "id": "a_hkreset", "label": T("hk_reset"), "disabled": True, "do": None}]""",
    b"""                elif t == "action" and it.get("value"):
""": b"""                elif it.get("keys"):
                    d.text((X(PW - 18), X(y + h / 2)), it["value"], font=F["value"], fill=var, anchor="rm")
                    right = 18 + F["value"].getlength(it["value"]) / S + 8
                elif t == "action" and it.get("value"):
""",
    # short animations follow the screen, which may show more than 60
    b'"60 fps \xc2\xb7 smooth"': b'"Smooth"',
    '"60 fps · akıcı"'.encode(): '"Akıcı"'.encode(),
    # a Turkish capital i keeps its dot
    b'T("wr_title", y=year).upper()': b'(T("wr_title", y=year).replace("i", "\\u0130") if LANG == "tr" else T("wr_title", y=year)).upper()',
}


def copy_to(folder):
    """coverglow.py and its fonts."""
    git = shutil.which("git") or os.path.expandvars(r"%LOCALAPPDATA%\Programs\MinGit\cmd\git.exe")
    source = subprocess.run([git, "-C", ROOT, "show", COMMIT + ":coverglow.py"], check=True, stdout=subprocess.PIPE).stdout
    for old, new in CHANGES.items():
        assert old in source, old
        source = source.replace(old, new)
    with open(os.path.join(folder, "coverglow.py"), "wb") as f:
        f.write(source + b'\n\ndef pct(n):\n    return f"{n}%" if LANG == "en" else f"%{n}"\n')
    shutil.copytree(os.path.join(ROOT, "fonts"), os.path.join(folder, "fonts"))
