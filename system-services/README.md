# wrist-stats

Local Rust prototype for counting selected BatteryStats history transitions and grouping LooperStats messages. Reads saved text files on the host. No Android permissions, network, dependencies or changes to the system image.

```sh
cargo test --locked --bin wrist-stats
cargo build --locked --release --bin wrist-stats
target/release/wrist-stats history history.txt > history.tsv
target/release/wrist-stats looper looper.txt > looper.tsv
```

Use a Samsung Battery History format 2 dump with timestamps like `12-14 08:35:39.405 054` and the standard dumpsys looper_stats column order. Keep files and output private. Tags and work sources may identify apps. Input is streamed. Memory scales with distinct keys and longest line. The counter in counters.rs needs no heap allocation.

History output starts with a screen-on count followed by TSV. Sensor starts are associated with the most recent preceding +screen within 250 ms on the same calendar day, in log order. Screen-off and clock changes cancel that window. This is a timing heuristic. Open sensors refer to the current segment and can reflect truncated data. Wake-lock transitions are global, so individual tags are counted without pairing. Abort entries are separate from wake reasons. The WLAN split on stderr uses explicit +wifi and -wifi markers and preserves unknown state. Multiple sources can share a wake reason.

Looper output groups by thread, attributed work source, handler and message across interactive states. CPU time covers recorded samples only. Numeric message codes are scoped to their handler and build. The two inputs can cover different periods. Neither output estimates energy or replaces live Android accounting.

## Timer replay

```sh
target/release/wrist-stats timers history.txt
python3 system-services/compare.py history.txt
```

The comparison needs a JDK (tested with Java 21, set JAVA_HOME or use PATH).
The timers, trace and bench modes buffer normalized events in memory. An event
is a triple of milliseconds since midnight, timer ID and action (+1, -1 or 0
for a global cut). Count the union of nested intervals per sensor and UID.
Wake-lock history records a global transition, so use one timer across tags.
Drop incomplete intervals on a new date, backwards timestamp, explicit time
correction, restart or overflow. Report interrupted, unmatched and open states
separately. Completed durations may undercount actual usage. They do not
measure CPU time or energy.

The driver compares all timer fields and checksums from four fresh processes
per implementation, alternating launch order. Each process warms up for 10
batches, then times 21 batches of 500 replays. Both reuse timer storage.
Measurements include resetting timers, replay and checksumming. They exclude
startup, parsing, output and JVM warmup batches. The reference is equivalent
Java logic on the host JVM, not Android BatteryStats or ART.

## Watch8 CPU comparison

With JAVA_HOME set to a JDK 21, the existing WATCH8_BUILD_TOOLS cache
(android35.jar and r8.jar), adb and Rust's armv7-linux-androideabi target:

```sh
python3 system-services/watch_bench.py history.txt "$ANDROID_SERIAL"
```

This targets SM-L335F. It builds an ARMv7 shared library and a dex file and
runs app_process32 in a temporary shell directory without installing an app.
Only numeric events are transferred. The runner removes its files on exit
when connected. Three processes compare all five fields per timer and check
each batch sum. Each process alternates execution order, warms up for 20
pairs and records 20 pairs of 50 replays. Output is nanoseconds of thread
CPU and wall time per replay. JNI overhead is included for Rust. ART uses
the Java reference, not the firmware's BatteryStats implementation.

## Partial lock model and history accounting

Run `target/release/wrist-stats power history.txt` to split complete global
wake-lock intervals by external power and the battery screen flag. The
screen flag is distinct from screen_doze. The same discontinuities as in
timer replay discard incomplete intervals. This is global history time,
not CPU time or Android's per-UID partial lock total.

The Rust model tracks one owner per token, deduplicates repeated acquires,
supports owner transfer, and reports first/last transitions to its caller.
The caller supplies monotonic timestamps and authorized locks. The model
does not control suspend. The global history adapter uses one synthetic
token because the dump does not contain Binder identities. Per-owner tests
use synthetic events only.

## Samsung partial releases and sensor replay

```sh
target/release/wrist-stats partial power.txt
target/release/wrist-stats batch sensors.txt
```

The partial command reads completed single-day Samsung `dumpsys power`
records with a duration and a `REL ... (partial)` suffix. It reconstructs a
half-open interval ending at each release. Each row has its own synthetic
token. Zero-duration releases count without adding time. Select one date and
one continuous time range before replay. Do not join multiple snapshots.
This cannot recover ongoing holds, disabled periods, real Binder tokens,
clock changes or missing records from a rolling log.

Raw milliseconds sum the durations. Union milliseconds count overlaps once
per UID. Shared nanoseconds divide each interval equally among distinct
active UIDs. The lowest UIDs receive any nanoseconds left over from division.
This is a local allocation rule, not Android's attribution algorithm. The
sum equals the union across all owners. The model's set_enabled operation
preserves the token but excludes disabled time from its active intervals.

The batch command reads the last-event timestamps for Samsung Step Counter
and LSM6DSV Accelerometer from a saved sensorservice dump. It simulates
three queue configurations. Each subscriber has an independent buffer.
The caller must schedule the earliest deadline and advance the queue even
if samples stop. The runner checks order and loss and flushes at end of
input. Batch counts are simulated deliveries, not hardware wakeups.

## ActivityManager binding replay

Run `target/release/wrist-stats bindings services.txt` on a single complete
Watch8 `dumpsys activity services` snapshot. The adapter checks each nested
connection against the global connection index (record, callback, flags and
AppBindRecord). It fails on missing or inconsistent entries. Dump identifiers
are only meaningful within a snapshot. They are not reusable Binder handles.

The registry groups records only for the same client process instance,
app binding, callback, target service instance and flags. Multiplicity and
AUTO_CREATE counts are preserved. Unbinding removes the client's records
for one callback. Client death removes all of that process's records.
Neither action implies the service can be stopped. Started services,
permissions, system policy, callbacks and Binder death notifications remain
outside this model.

The command compares every individual simulated unbind and client death
against a fresh count over ungrouped records. These simulations do not
measure real call rates, memory savings or energy use.

## Runtime and system threads

```sh
system-services/capture-runtime.sh "$ANDROID_SERIAL" 30 diagnostics/runtime-example
target/release/wrist-stats cpu diagnostics/runtime-example/sched-a diagnostics/runtime-example/sched-b
target/release/wrist-stats gc diagnostics/runtime-example/gc.log
target/release/wrist-stats looper diagnostics/runtime-example/loops
```

Use a new private directory for each capture. The script runs a single ADB
shell and reads system_server thread names and schedstat counters around a
sleep. It then reads existing ART and LooperStats logs. It changes no settings
and does not request a heap dump. The measured uptime interval may exceed
the requested sleep. Thread reads are sequential, not atomic. CPU is the
first schedstat field, in nanoseconds. Compare samples from the same boot.

The GC report uses the retained threadtime log, which may extend beyond the
CPU interval and may omit collections. PID and TID zero denote the combined
row. Sizes are approximate, converted from ART's rounded text. Elapsed GC
time includes concurrent work. Pause totals add individual pause phases.
Neither is collector CPU time. LooperStats includes android.display,
android.anim and android.anim.lf and reports sampled CPU only.

## BatteryStats partial wake-lock reconciliation

Capture two snapshots on the same watch in the same battery statistics epoch.
Do not reset the counters. Keep the files private as they contain app tags.

```sh
adb shell dumpsys batterystats -c > before.txt
# After the interval of interest
adb shell dumpsys batterystats -c > after.txt
target/release/wrist-stats awl before.txt after.txt
```

This command accepts the Galaxy Watch8 checkin v9 layout with lifetime
rows (l). For a UID, awl_ms is Android's aggregate partial duration delta.
The tag rows give unpooled actual duration and count deltas from wl. The
summary shows their sum and its difference from awl. Overlapping tags can
make the sum larger than the UID union. A cross-UID sum can also double
count time. New counters start at zero. Missing or decreasing counters
cause an error. Some resets cannot be detected from two snapshots alone.

Use partial separately for Samsung REL records. They can report zero duration
even for events timed by BatteryStats. Do not mix the two sources or use
a multiplier to compensate. The awl command reads platform counters and
does not independently reproduce Android's timing from release events.
