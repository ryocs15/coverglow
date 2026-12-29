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
    # changing the volume ends the alarm
    b'        self._duck and self._duck.update(orig=None)\n': b'''        self._duck and self._duck.update(orig=None)
        if self._alarm_fade and self._alarm_fade["t0"] is not None:
            self._alarm_fade = None
            self._vol_mark(None)
''',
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
