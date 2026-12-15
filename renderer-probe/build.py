"""Build the diagnostic Rust-backed legacy watch face without Android Studio."""
import datetime
import os
import pathlib
import subprocess
import zipfile
from fetch_health_deps import dependencies

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import NameOID

root = pathlib.Path(__file__).resolve().parent
from prepare import CACHE as tools
surface = os.environ.get("WATCH8_SURFACE", "1") == "1"
variant = os.environ.get("WATCH8_HEALTH", "androidx")
if variant not in ("androidx","probe","wire") or (not surface and variant != "androidx"):
    raise ValueError("Invalid health variant")
wire = variant != "androidx"
src = root / "surface" if surface else root
build = root / "build"
if surface:
    build = build / (variant if wire else "surface")
platform = tools / ("android35.jar" if surface else "android.jar")
build.mkdir(exist_ok=True, parents=True)
java = pathlib.Path((tools / "jre-home.txt").read_text()) / "bin/java"
health_jars = [] if wire else dependencies(tools)


def run(*args):
    subprocess.run([str(a) for a in args], check=True, cwd=root)


sysroot = pathlib.Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
host = subprocess.check_output(["rustc", "-vV"], text=True).split("host: ")[1].splitlines()[0]
native = build / "lib/armeabi-v7a/librustclock.so"
native.parent.mkdir(parents=True, exist_ok=True)
# Only the Android device supplies libjnigraphics.so. Create a link-time
# symbol table for its three public NDK functions, outside the packaged lib/.
linker = sysroot / "lib/rustlib" / host / "bin/rust-lld"
stub = build / "jnigraphics-stub.c"
stub.write_text("".join(f"void AndroidBitmap_{name}(void) {{}}\n"
                        for name in ("getInfo", "lockPixels", "unlockPixels")))
lib = "libjnigraphics.so"
if surface:
    lib = "libandroid.so"
    stub = build / "window-stub.c"
    stub.write_text("".join(f"void ANativeWindow_{name}(void) {{}}\n"
                            for name in ("fromSurface", "getWidth", "getHeight", "lock", "unlockAndPost", "release")))
run("clang", "--target=armv7-linux-androideabi28", "-fPIC", "-c", stub, "-o", build / "stub.o")
subprocess.run([linker, "-flavor", "gnu", "-shared", "-soname", lib,
                build / "stub.o", "-o", build / lib], check=True,
               env={**os.environ, "DYLD_LIBRARY_PATH": str(sysroot / "lib")})
run("rustc", root / "native/clock.rs", *(["--cfg", "health_wire"] if wire else []), *(["--cfg", "direct_surface"] if surface else []), "-L", "native=" + str(build), "--edition=2021", "--crate-type=cdylib",
    "--target=armv7-linux-androideabi", "-C", "panic=abort", *(["-C", "lto=fat"] if surface else []), "-C", "opt-level=s",
    "-C", "strip=debuginfo", "-C", "linker=" + str(sysroot / "lib/rustlib" / host / "bin/rust-lld"),
    "-C", "linker-flavor=ld.lld", "-o", native)

if surface:
    import sys
    run(sys.executable, src / "check_elf.py", native)
classes = build / "classes"
classes.mkdir(exist_ok=True)
classpath = os.pathsep.join(str(p) for p in
    [platform, tools / "wearable-support.jar", tools / "wearable.jar"] + health_jars)
sources = sorted((src / "java").rglob("*.java"))
manifest = src / "AndroidManifest.xml"
if wire:
    client = root / "health-client"
    sources = [p for p in sources if p.name != "HeartRateService.java"]
    sources.extend([client / "HeartRateService.java", client / "PulseCard.java", client / "StepCard.java"])
    if variant == "probe":
        sources.append(client / "Probe.java")
        manifest = client / "AndroidManifest.xml"
    else:
        manifest = build / "AndroidManifest.xml"
        manifest.write_text((src / "AndroidManifest.xml").read_text().replace(
            'android:versionCode="9" android:versionName="0.9"',
            'android:versionCode="14" android:versionName="0.14"').replace(
            '<queries>', '<uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED"/>\n    <queries>').replace(
            '</application>', (client / "provider.xml").read_text() + '</application>'))
run(java, "-jar", tools / "ecj.jar", "-source", "8", "-target", "8", "-proc:none",
    "-classpath", classpath, "-d", classes, *sources)
with zipfile.ZipFile(build / "classes.jar", "w") as z:
    for path in classes.rglob("*.class"):
        z.write(path, path.relative_to(classes))
dex = build / "dex"
dex.mkdir(exist_ok=True)
for old in dex.glob("*.dex"):
    old.unlink()
compiler = ["com.android.tools.r8.R8", "--release", "--pg-conf", src / "keep.pro"] if surface else ["com.android.tools.r8.D8"]
run(java, "-cp", tools / "r8.jar", *compiler, "--min-api", "28",
    "--lib", platform, "--lib", tools / "wearable.jar", "--output", dex,
    build / "classes.jar", tools / "wearable-support.jar", *health_jars)
run(tools / "aapt2", "compile", "--dir", root / "res", "-o", build / "resources.zip")
unsigned = build / "unsigned.apk"
run(tools / "aapt2", "link", "-o", unsigned, "-I", platform,
    "--manifest", manifest, build / "resources.zip")
with zipfile.ZipFile(unsigned, "a", zipfile.ZIP_DEFLATED) as z:
    for path in dex.glob("*.dex"):
        z.write(path, path.name)
    z.write(native, "lib/armeabi-v7a/librustclock.so")

key_path, cert_path = build / "test-key.der", build / "test-cert.der"
if variant == "wire":
    key_path, cert_path = (root / "build/surface" / name for name in ("test-key.der", "test-cert.der"))
    if not key_path.exists() or not cert_path.exists():
        raise RuntimeError("Build the AndroidX baseline first to establish rollback signing keys")
if not key_path.exists():
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "Watch8 diagnostic probe")])
    now = datetime.datetime.now(datetime.timezone.utc)
    cert = (x509.CertificateBuilder().subject_name(name).issuer_name(name)
            .public_key(key.public_key()).serial_number(x509.random_serial_number())
            .not_valid_before(now - datetime.timedelta(days=1))
            .not_valid_after(now + datetime.timedelta(days=365)).sign(key, hashes.SHA256()))
    key_path.write_bytes(key.private_bytes(serialization.Encoding.DER,
                         serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
    key_path.chmod(0o600)
    cert_path.write_bytes(cert.public_bytes(serialization.Encoding.DER))
signer = build / "signer"
signer.mkdir(exist_ok=True)
run(java, "-jar", tools / "ecj.jar", "-source", "8", "-target", "8", "-proc:none",
    "-classpath", tools / "apksig.jar", "-d", signer, root / "tools/SignApk.java")
run(java, "-cp", str(signer) + os.pathsep + str(tools / "apksig.jar"), "SignApk",
    key_path, cert_path, unsigned, build / "rust-renderer-probe.apk")
print(build / "rust-renderer-probe.apk")

# Build the shell helper separately; it runs under ADB's existing UID and grants.
helper = build / "helper"
helper.mkdir(exist_ok=True)
run(java, "-jar", tools / "ecj.jar", "-source", "8", "-target", "8", "-proc:none",
    "-classpath", platform, "-d", helper, root / "tools/SetWallpaper.java")
with zipfile.ZipFile(helper / "helper.jar", "w") as z:
    for path in helper.glob("*.class"):
        z.write(path, path.name)
(helper / "dex").mkdir(exist_ok=True)
run(java, "-cp", tools / "r8.jar", "com.android.tools.r8.D8", "--min-api", "28",
    "--lib", platform, "--output", helper / "dex", helper / "helper.jar")
with zipfile.ZipFile(helper / "helper-dex.jar", "w") as z:
    z.write(helper / "dex/classes.dex", "classes.dex")
print(helper / "helper-dex.jar")
