"""Run an ephemeral ARMv7 benchmark using the existing Watch8 build cache."""
import os
from pathlib import Path
import secrets
from statistics import median
import subprocess
import sys
import tempfile

src = Path(__file__).resolve().parent
tools = Path(os.environ.get("WATCH8_BUILD_TOOLS", "/tmp/watch8-buildtools"))
jdk = Path(os.environ["JAVA_HOME"]) / "bin"


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def build(tmp, history):
    run("cargo", "build", "--release", "--offline", "--locked", "--bin", "wrist-stats")
    events = output("target/release/wrist-stats", "trace", history)
    (tmp / "events").write_text(events + "\n")
    triples = [list(map(int, row.split())) for row in events.splitlines()]
    count = 1 + max(row[1] for row in triples)
    if count > 256:
        raise ValueError("Too many timers for stack buffer")
    trace = tmp / "trace.rs"
    trace.write_text(f"const COUNT:usize={count};static EVENTS:&[[i32;3]]=&{triples};")
    root = Path(output("rustc", "--print", "sysroot"))
    host = output("rustc", "-vV").split("host: ")[1].splitlines()[0]
    linker = root / "lib/rustlib" / host / "bin/rust-lld"
    run("rustc", src / "watch.rs", "--edition=2021", "--crate-type=cdylib",
        "--target=armv7-linux-androideabi", "-Cpanic=abort", "-Copt-level=3",
        "-Clinker=" + str(linker), "-Clinker-flavor=ld.lld", "-o", tmp / "libtimer.so",
        env={**os.environ, "WRIST_TRACE": str(trace)})
    run(jdk / "javac", "--release", "11", "-classpath", tools / "android35.jar",
        "-d", tmp, src / "TimerBench.java", src / "WatchBench.java")
    run(jdk / "java", "-cp", tools / "r8.jar", "com.android.tools.r8.D8",
        "--min-api", "33", "--lib", tools / "android35.jar", "--output", tmp,
        *tmp.glob("*.class"))


def execute(tmp, serial):
    adb = ["adb", "-s", serial]
    if output(*adb, "shell", "getprop", "ro.product.model") != "SM-L335F":
        raise RuntimeError("Unexpected watch model")
    remote = "/data/local/tmp/wristbench-" + secrets.token_hex(6)
    run(*adb, "shell", "mkdir", "-m", "700", remote)
    try:
        run(*adb, "push", tmp / "classes.dex", tmp / "libtimer.so", tmp / "events", remote)
        run(*adb, "shell", "chmod", "400", remote + "/classes.dex")
        for fork in range(3):
            result = output(*adb, "shell", "CLASSPATH=" + remote + "/classes.dex",
                            "app_process32", "/system/bin", "WatchBench",
                            remote + "/libtimer.so", remote + "/events")
            print(result, flush=True)
            for name in ("Rust", "ART"):
                samples = [list(map(int, row.split()[1:])) for row in result.splitlines()
                           if row.startswith(name + " ")]
                if len(samples) != 20 or "matched " not in result:
                    raise RuntimeError("Incomplete run")
                print("median", fork, name, *map(median, zip(*samples)), flush=True)
    finally:
        run(*adb, "shell", "rm", "-rf", remote)
        run(*adb, "shell", "test", "!", "-e", remote)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        build(Path(folder), sys.argv[1])
        execute(Path(folder), sys.argv[2])
