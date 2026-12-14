"""Compare identical timer workloads. Run from repository root with Java 21."""
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile


def compare(history):
    java = Path(os.environ["JAVA_HOME"]) / "bin" if "JAVA_HOME" in os.environ else Path()
    rust = Path("target/release/wrist-stats")
    subprocess.run(["cargo", "build", "--release", "--locked", "--offline",
                    "--bin", "wrist-stats"], check=True)
    with tempfile.TemporaryDirectory() as tmp:
        events = Path(tmp) / "events.txt"
        with events.open("wb") as stream:
            subprocess.run([rust, "trace", history], stdout=stream, check=True)
        subprocess.run([java / "javac", "-d", tmp, Path(__file__).with_name("TimerBench.java")],
                       check=True)
        commands = {"Rust": [rust, "bench", history],
                    "Java": [java / "java", "-cp", tmp, "TimerBench", events]}
        samples = {name: [] for name in commands}
        baseline = None
        for fork in range(4):
            for name in (list(commands) if fork % 2 == 0 else list(reversed(commands))):
                result = subprocess.run(commands[name], text=True, capture_output=True, check=True)
                rows = result.stdout.splitlines()
                if name == "Rust":
                    rows = [r.rsplit("\t", 1)[0] for r in rows[1:]]
                measures = [list(map(int, line.split())) for line in result.stderr.splitlines()]
                if len(measures) != 21 or not rows:
                    raise ValueError("Incomplete benchmark")
                if baseline is None:
                    baseline = rows, measures[0][1]
                if rows != baseline[0] or any(check != baseline[1] for _, check in measures):
                    raise ValueError(f"{name} timer results differ in fork {fork}")
                samples[name].extend(t for t, _ in measures)
                print(name, fork + 1, "median ns", statistics.median(t for t, _ in measures))
        print(len(baseline[0]), "matching timers,", len(events.read_text().splitlines()), "records")
        for name, values in samples.items():
            q = statistics.quantiles(values, n=4)
            print(name, "ns/replay median", statistics.median(values), "IQR", q[0], q[2])


if __name__ == "__main__":
    compare(sys.argv[1])
