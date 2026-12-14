# wrist-rs

A Rust watch face and a small set of tools for Wear OS, built and tested on a Samsung Galaxy Watch8 (SM-L335F). The goal is a week between charges while keeping wrist wake, phone notifications, passive heart rate and manual GPS workouts. **Seven days remains a target.** There is no controlled battery-life comparison yet.

**Wrist RS Puls 0.13** runs Rust on the watch for an event-driven pulse image. The time and steps use the Wear OS runtime. See [the hybrid build](#hybrid-build-013).

**Wrist RS 0.12** is a separate [Watch Face Format](https://developer.android.com/training/wearables/wff/) package. The Rust renderer generates the time glyphs during the build. Wear OS renders the face on the watch. The system step and heart rate providers supply the two editable complications. The older native app remains available for the meter and renderer experiments.

Version 0.9 filters passive health updates and schedules frame updates in Rust. The watch face shows time, date, battery level, daily steps, and the most recent heart rate with its age. Open **Rust Watch → Steg + höjd** for a step counter and a relative altimeter. The interface is currently in Swedish. **Nollställ** resets both references for the current session.

## How it works

- [Renderer](renderer-probe/native/clock.rs) draws digits and glyphs into pixels. The [frame scheduler](renderer-probe/native/schedule.rs) converts local minutes into calendar fields and compares the new display state with the last posted frame. The [window code](renderer-probe/native/window.rs) locks an Android native window, respects the returned damage rectangle, and posts the frame. It redraws the full surface when Android expands the requested region.
- [Meter](renderer-probe/native/meter.rs) counts steps from a baseline and filters pressure changes. [Relative height](renderer-probe/native/readings.rs) uses a local pressure reference. Weather changes can affect readings. The result is not elevation above sea level.
- [Android bridge](renderer-probe/surface/java/dev/watch8/surface/) handles the wallpaper lifecycle, launcher, system clock, sensor callbacks and passive Health Services data. The meter releases both direct sensor subscriptions when it loses focus. The face keeps using passive daily totals. Samsung Health and Google Play services stay installed.

The app stores recent health values in local preferences. It has no network permission. It does not replace the watch firmware or system launcher.

## Test on a development machine

With stable Rust installed, run the following from the repository root. No watch or Android SDK is needed for these tests.

```sh
cargo test --locked
```

Tests cover drawing bounds, full-day redraw comparisons, sensor resets, pressure calculations, local day boundaries, daylight saving time and menu hit targets.

## Build the experimental APK

The build script targets macOS and the watch's 32-bit ARM ABI. It uses Rust with rustup, Python 3, Java 21 and Clang from the Xcode command line tools. Set `JAVA_HOME` to your Java 21 home. No Android Studio installation is required.

```sh
rustup target add armv7-linux-androideabi
python3 -m venv .venv
. .venv/bin/activate
python -m pip install cryptography
python renderer-probe/prepare.py
python renderer-probe/build.py
```

The two scripts fetch the Android 35 platform, build tools and dependencies, verifying downloads against [pinned checksums](renderer-probe/checksums.json). The first build creates a private development key in `renderer-probe/build/surface/`. Keep the key and certificate together, backed up privately. Deleting the build directory also deletes this key. Android requires the same signer for an in-place update.

## Try it on a watch

Use Android Platform Tools and a paired ADB connection. Replace `SERIAL` with the watch entry from `adb devices`.

```sh
adb -s SERIAL install -r renderer-probe/build/surface/rust-renderer-probe.apk
adb -s SERIAL shell am start -n dev.watch8.surface/.Menu
```

Grant physical activity and sensor permissions in the watch's app settings if you want steps and heart rate. Passive heart rate also needs background access. A reading can take time to arrive.

### Register Wrist RS 0.12 with Wear OS

After the default build has created the local signer, run the following. The WFF APK installs independently of the native APK. You can also choose Wrist RS from the watch face picker. Note your previous favorite before switching.

```sh
python3 renderer-probe/wff/build.py
adb -s SERIAL install -r renderer-probe/build/wff/wrist.apk
sh renderer-probe/wff/select.sh SERIAL select
sh renderer-probe/wff/select.sh SERIAL status
```

The [Rust exporter](renderer-probe/wff/export.rs) checks the reassembled time strip against all 1,440 frames of the 24-hour clock. The package contains no DEX or native library. It has a separate ID, `dev.watch8.wrist`. Updating the package preserved the favorite on SM-L335F. Provider availability, formatting and lock-screen visibility depend on the watch. The face hides both complications in ambient mode. It displays the provider's pulse text without the native client's age label. Use the picker to switch back to your previous face before uninstalling Wrist RS.

The legacy service was discoverable by Android but Wear Services blocked its registration on the tested watch. Directly setting the wallpaper temporarily displayed Rust while Wear OS retained the old favorite. Wear Services later restored the old favorite. The following legacy instructions are for renderer experiments only.

### Hybrid build 0.13

Build the default app first for its signing key, then install the provider before the WFF package. The wire build updates the existing dev.watch8.surface app. The second APK is a new watch face called Wrist RS Puls. Keep 0.12 installed for rollback.

```sh
WATCH8_HEALTH=wire python3 renderer-probe/build.py
WRIST_PULSE=1 python3 renderer-probe/wff/build.py
adb -s SERIAL install -r renderer-probe/build/wire/rust-renderer-probe.apk
adb -s SERIAL install -r renderer-probe/build/hybrid/wrist.apk
sh renderer-probe/wff/select.sh SERIAL hybrid
```

The provider needs the same foreground and background sensor permissions as the native app. The default 0.13 pulse slot uses the native provider when available, with system heart rate text as a fallback. The other slot uses system steps. The face remains registered through Wear Services.

The [Rust renderer](renderer-probe/native/pulse_card.rs) draws a 224 × 72 RGBA image with the BPM and local measurement time. The Wear OS runtime caches the image. No minute timer or periodic complication refresh is scheduled. New passive samples request a refresh. Readings older than six hours are excluded and the sample time can be checked directly on the face. The provider suppresses readings requested while locked. Previously delivered images depend on the watch's lock-screen privacy settings. Check the actual locked display before relying on it.

On the test watch, selecting a different face did not reliably deliver the provider deactivation callback. The provider also checks the system wallpaper ID on a change broadcast and on passive delivery after process eviction. A change drops the old subscription and requests a fresh update for any still-active slot. Check logs with `adb -s SERIAL logcat -s WristPulse RustClockHealth`. The client uses an internal API that can change after updates.

To return to 0.12, choose Wrist RS or run `sh renderer-probe/wff/select.sh SERIAL select`. Restoring the previous APK separately requires a matching signing key. Never use the legacy role helper to activate the hybrid. Replacing both wallpaper roles with the native surface while Wear Services still expects WFF triggered ten retries on SM-L335F.

### Experimental watch face selection

The face uses a deprecated Wear OS service and a device-specific ADB helper. Support in the standard picker and persistence across reboots are unverified. Only try this if you can restore a working face. The menu works independently.

First record your existing wallpaper component. Keep the exact package/class pair so you can switch back.

```sh
adb -s SERIAL shell dumpsys wallpaper | grep mWallpaperComponent
adb -s SERIAL push renderer-probe/build/surface/helper/helper-dex.jar /data/local/tmp/wrist-helper.jar
adb -s SERIAL shell 'CLASSPATH=/data/local/tmp/wrist-helper.jar app_process /system/bin SetWallpaper dev.watch8.surface/dev.watch8.surface.RustClock'
adb -s SERIAL shell dumpsys wallpaper | grep mWallpaperComponent
```

To restore, substitute the saved pair for `ORIGINAL_PACKAGE/ORIGINAL_CLASS`. Check the watch display before uninstalling anything.

```sh
adb -s SERIAL shell 'CLASSPATH=/data/local/tmp/wrist-helper.jar app_process /system/bin SetWallpaper ORIGINAL_PACKAGE/ORIGINAL_CLASS'
adb -s SERIAL shell dumpsys wallpaper | grep mWallpaperComponent
```

## Measurements

| Build | Signed development APK | App-owned full-frame pixel buffers |
| --- | ---: | ---: |
| 0.5 | 3,449,507 bytes | 1 |
| 0.6 | 193,202 bytes | 0 |
| 0.7 | 197,298 bytes | 0 |
| 0.8 | 148,146 bytes | 0 |
| 0.9 | 152,242 bytes | 0 |
| 0.10 (experimental) | 45,746 bytes | 0 |

R8 dependency shrinking and direct rendering landed together in 0.6. Android still manages display buffers. Removing one 480 × 480 RGBA bitmap eliminates 921,600 bytes of application pixel storage. APK size cannot predict battery life.

On the test watch, opening the meter in 0.7 increased step-counter subscriptions from one to two and barometer subscriptions from zero to one. Both returned to baseline when the watch went idle. Physical elevation accuracy and long-term power use remain unverified.

## License

Licensed under the [MIT License](LICENSE).


Version 0.8 also enables R8 optimization. On a 480 × 480 display, a change to only the step count or battery level requests a 480 × 14 region. Android may expand this to the full surface. Tests compare partial updates with full redraws and check all dates in a 400-year Gregorian cycle.

## Passive health updates in 0.9

AndroidX delivers passive samples. Rust filters the latest candidates for each batch. A mixed batch triggers at most one preference revision for the face. Repeated daily totals are skipped, while a newer pulse with the same BPM refreshes its age. With a valid saved pulse, registration skips [flushAsync](https://developer.android.com/reference/androidx/health/services/client/PassiveMonitoringClient). The reading can stay old until the next passive delivery.

After setting up the build tools, run the isolated fixture on a watch. It feeds synthetic AndroidX points to the production callback in a separate package without sensor permissions. Check the latest log entry for PASS.

```sh
python3 renderer-probe/health-test/build.py
adb -s SERIAL install renderer-probe/build/health-check.apk
adb -s SERIAL shell am start -W -n dev.watch8.healthcheck/dev.watch8.surface.HealthCheck
adb -s SERIAL logcat -d -s WristHealthTest | tail
adb -s SERIAL uninstall dev.watch8.healthcheck
```

## Experimental 0.10 passive client (historical)

The default build remains the AndroidX 0.9 fallback. Build it first to create the local signing key. Keep the key and both APKs for rollback.

```sh
python3 renderer-probe/build.py
WATCH8_HEALTH=wire python3 renderer-probe/build.py
adb -s SERIAL install -r renderer-probe/build/wire/rust-renderer-probe.apk
# Restore the debuggable baseline with the same signing key
adb -s SERIAL install -r -d renderer-probe/build/surface/rust-renderer-probe.apk
```

[wire.rs](renderer-probe/native/wire.rs) encodes requests and reads the two passive data types directly from protobuf bytes. [HeartRateService](renderer-probe/health-client/HeartRateService.java) handles Android service binding, Parcel framing and callbacks. The provider remains installed and controls sample timing. The listener retains the PASSIVE_DATA_BINDING permission. This implementation targets the internal Binder API v4 observed on SM-L335F and the AndroidX 1.1.0 wire format. Provider updates may break it. Roll back if registration fails or readings stop updating.

The signed APK dropped from 152,242 to 45,746 bytes. DEX dropped from 279,356 to 43,512 bytes and from 264 classes to 25. The ARM library grew from 17,932 to 21,224 bytes. Battery life, CPU time and resident memory were not measured.

For an isolated integration check, build with WATCH8_HEALTH=probe. The APK in build/probe uses dev.watch8.healthcheck, the same temporary package name as the synthetic test above. Remove the synthetic test before installing the probe. Unlike the synthetic test, the probe needs the same sensor, background and activity permissions as the face. Launch dev.watch8.healthcheck/dev.watch8.surface.Probe, check RustClockHealth logs for registration (11), flush (7) and delivery, then launch with --ez clear true to unregister (13) and uninstall the probe. The probe checks a synthetic mixed AndroidX event in memory and stores real readings only in its own private preferences.

## Shared watch face (experimental 0.11)

The wire build at commit ffce14a produces 0.11. On the tested SM-L335F (API 37, user 0), install the wire build as above, then run:

```sh
sh renderer-probe/tools/watch-roles.sh SERIAL both
```

This changes both live wallpaper roles. It replaces the existing lock wallpaper. The helper uses a version-specific Android interface and checks the resulting assignments. The face renders time and date only when hidden, in preview, in ambient mode or when Android reports a locked device. Verify actual lock and unlock behavior before relying on it for privacy.

To restore this project's earlier split configuration, run the following **before** installing an older build. This assumes the original lock face was Samsung InfoModular.

```sh
sh renderer-probe/tools/watch-roles.sh SERIAL split
```

One Rust engine handles both roles. Wear OS can still bind the Samsung watch face control service separately. Stopping that package can reset the selected face. No memory or energy saving has been established.
