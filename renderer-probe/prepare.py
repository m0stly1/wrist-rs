"""Populate a local Android build cache for macOS. No SDK installation needed."""
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parent
CACHE = Path(os.environ.get("WATCH8_BUILD_TOOLS", ROOT / "build" / "tools")).resolve()
GOOGLE = "https://dl.google.com/dl/android/maven2/"
ARTIFACTS = {
    "platform35.zip": "https://dl.google.com/android/repository/platform-35_r02.zip",
    "ecj.jar": "https://repo.maven.apache.org/maven2/org/eclipse/jdt/ecj/3.40.0/ecj-3.40.0.jar",
    "wearable-support.aar": GOOGLE + "com/google/android/support/wearable/2.9.0/wearable-2.9.0.aar",
    "wearable.jar": GOOGLE + "com/google/android/wearable/wearable/2.9.0/wearable-2.9.0.jar",
    "aapt2.jar": GOOGLE + "com/android/tools/build/aapt2/9.5.3-16666295/aapt2-9.5.3-16666295-osx.jar",
    "apksig.jar": GOOGLE + "com/android/tools/build/apksig/9.5.3/apksig-9.5.3.jar",
    "r8.jar": GOOGLE + "com/android/tools/r8/9.6.1/r8-9.6.1.jar",
}
PINS = json.loads((ROOT / "checksums.json").read_text())

def download(path, url):
    data = path.read_bytes() if path.exists() else urllib.request.urlopen(url, timeout=120).read()
    if hashlib.sha256(data).hexdigest() != PINS[path.name]:
        raise ValueError(f"Checksum mismatch for {path.name}")
    if not path.exists():
        path.write_bytes(data)

def fetch_tool(name):
    download(CACHE / name, ARTIFACTS[name])

def main():
    if sys.platform != "darwin":
        raise SystemExit("The pinned aapt2 build is for macOS. Host tests use cargo test.")
    home = os.environ.get("JAVA_HOME") or subprocess.check_output(
        ["/usr/libexec/java_home", "-v", "21"], text=True).strip()
    if not (Path(home) / "bin/java").is_file():
        raise SystemExit("Set JAVA_HOME to a Java 21 installation")
    CACHE.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        list(pool.map(fetch_tool, ARTIFACTS))
    for src, entry, dest in [("platform35.zip", "android.jar", "android35.jar"),
                             ("aapt2.jar", "aapt2", "aapt2"),
                             ("wearable-support.aar", "classes.jar", "wearable-support.jar")]:
        with zipfile.ZipFile(CACHE / src) as archive:
            member, = [name for name in archive.namelist() if name.split("/")[-1] == entry]
            (CACHE / dest).write_bytes(archive.read(member))
    (CACHE / "aapt2").chmod(0o755)
    (CACHE / "jre-home.txt").write_text(home)
    print("Android tools verified")

if __name__ == "__main__":
    main()
