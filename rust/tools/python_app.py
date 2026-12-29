"""The Python app (1.4.1, the last one) as the comparison tools need it: taken from git, since it is not
in the folder any more."""
import os
import shutil
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
COMMIT = "9938df7"   # also the branch python-1.4


def copy_to(folder):
    """coverglow.py and its fonts."""
    git = shutil.which("git") or os.path.expandvars(r"%LOCALAPPDATA%\Programs\MinGit\cmd\git.exe")
    source = subprocess.run([git, "-C", ROOT, "show", COMMIT + ":coverglow.py"], check=True, stdout=subprocess.PIPE).stdout
    with open(os.path.join(folder, "coverglow.py"), "wb") as f:
        f.write(source)
    shutil.copytree(os.path.join(ROOT, "fonts"), os.path.join(folder, "fonts"))
