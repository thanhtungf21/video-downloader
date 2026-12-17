import os
from pathlib import Path

def base(env, default):
    return Path(os.environ.get(env) or Path.home() / default).expanduser()

DATA = base("XDG_DATA_HOME", ".local/share") / "tvideo-downloader"
CONFIG = base("XDG_CONFIG_HOME", ".config") / "tvideo-downloader"
BIN = DATA / "bin"
OUTPUT = Path.home() / "Videos" / "TVideo Downloader"
