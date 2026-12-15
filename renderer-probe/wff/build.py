"""Generate a code-free WFF package from the host build of the Rust renderer."""
import os
from pathlib import Path
import struct
import subprocess
import zipfile
import zlib

here = Path(__file__).resolve().parent
root = here.parent
steps = os.environ.get("WRIST_STEPS") == "1"
hybrid = steps or os.environ.get("WRIST_PULSE") == "1"
build = root / ("build/daily" if steps else "build/hybrid" if hybrid else "build/wff")
tools = Path(os.environ.get("WATCH8_BUILD_TOOLS", root / "build/tools")).resolve()
base = root / "build/surface"
res = build / "res"


def run(*args):
    subprocess.run(args, cwd=build, check=True)


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


def png(name, width, height):
    rgba = (build / (name + ".rgba")).read_bytes()
    stride = width * 4
    if len(rgba) != stride * height:
        raise ValueError(f"Unexpected buffer size for {name}")
    # PNG filter 0 on each scanline, 8 bits per channel, RGBA.
    raw = b"".join(b"\0" + rgba[i:i + stride] for i in range(0, len(rgba), stride))
    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
    data += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    (res / "drawable-nodpi" / (name + ".png")).write_bytes(data)


def main():
    for path in ("signer/SignApk.class", "test-key.der", "test-cert.der"):
        if not (base / path).is_file():
            raise SystemExit("Build renderer-probe/build.py first to prepare the signer and key")
    for folder in ("drawable-nodpi", "xml", "raw"):
        (res / folder).mkdir(exist_ok=True, parents=True)
    run("rustc", "--edition=2021", "--cfg", "export_wff", "-A", "dead_code", "-O",
        root / "native/clock.rs", "-o", "export")
    run(build / "export")
    digits = []
    for i in range(10):
        png(f"digit{i}", 95, 140)
        digits.append(f'<Character name="{i}" resource="digit{i}" width="95" height="140"/>')
    png("colon", 25, 140)
    png("preview", 480, 480)
    (res / "xml/watch_face_info.xml").write_text(
        '<WatchFaceInfo><Preview value="@drawable/preview"/></WatchFaceInfo>')
    template = (here / "watchface.xml").read_text()
    manifest = here / "AndroidManifest.xml"
    if hybrid:
        content = manifest.read_text().replace("dev.watch8.wrist", "dev.watch8.hybrid")
        content = content.replace("Wrist RS", "Wrist RS Puls").replace('versionCode="12"', 'versionCode="13"')
        manifest = build / "AndroidManifest.xml"
        content = content.replace('versionName="0.12"', 'versionName="0.13"')
        if steps:
            content = content.replace("dev.watch8.hybrid", "dev.watch8.daily").replace("Wrist RS Puls", "Wrist RS Steg")
            content = content.replace('versionName="0.13"', 'versionName="0.14"').replace('versionCode="13"', 'versionCode="14"')
            template = template.replace('<DefaultProviderPolicy defaultSystemProvider="STEP_COUNT"',
                '<DefaultProviderPolicy primaryProvider="dev.watch8.surface/dev.watch8.surface.StepCard" '
                'primaryProviderType="SHORT_TEXT" defaultSystemProvider="STEP_COUNT"')
        manifest.write_text(content)
        start = template.index('<ComplicationSlot slotId="2"')
        end = template.index('</ComplicationSlot>', start) + len('</ComplicationSlot>')
        template = template[:start] + (here / "pulse.xml").read_text() + template[end:]
    (res / "raw/watchface.xml").write_text(template.replace("<!-- DIGITS -->", "\n".join(digits)))
    run(tools / "aapt2", "compile", "--dir", res, "-o", "resources.zip")
    run(tools / "aapt2", "link", "-o", "unsigned.apk", "-I", tools / "android35.jar",
        "--manifest", manifest, "resources.zip")
    java = Path((tools / "jre-home.txt").read_text().strip()) / "bin/java"
    classpath = os.pathsep.join(map(str, (base / "signer", tools / "apksig.jar")))
    run(java, "-cp", classpath, "SignApk", base / "test-key.der", base / "test-cert.der",
        "unsigned.apk", "wrist.apk")
    with zipfile.ZipFile(build / "wrist.apk") as apk:
        if any(name.endswith((".dex", ".so")) for name in apk.namelist()):
            raise ValueError("The WFF package must contain resources only")
        apk.getinfo("res/raw/watchface.xml")
    print(build / "wrist.apk")


if __name__ == "__main__":
    main()
