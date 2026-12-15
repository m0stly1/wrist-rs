# Build and install wrist-rs

[Overview](README.md) · [History](HISTORY.md) · [Rollback](#rollback)

These are development builds for the Galaxy Watch8 SM-L335F. The UI is in Swedish. The companion uses the internal Health Services Binder API v4 observed on this watch and the AndroidX 1.1.0 wire format. Provider updates can break it. Keep a working favorite available.

## Prepare the development machine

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

The default build prepares the signer and produces the AndroidX 0.9 fallback. Leave that APK on the computer for now.

## Install 0.14

Use Android Platform Tools and a paired ADB connection. Replace `SERIAL` with the watch entry from `adb devices`. Note your current favorite. Install the companion first.

```sh
sh renderer-probe/wff/select.sh SERIAL status
WATCH8_HEALTH=wire python3 renderer-probe/build.py
WRIST_STEPS=1 python3 renderer-probe/wff/build.py
adb -s SERIAL install -r renderer-probe/build/wire/rust-renderer-probe.apk
adb -s SERIAL install -r renderer-probe/build/daily/wrist.apk
```

In the app settings for **Rust Watch**, allow physical activity and sensor access, including background access for passive heart rate. Then select **Wrist RS Steg** in the picker or use the helper.

```sh
sh renderer-probe/wff/select.sh SERIAL daily
sh renderer-probe/wff/select.sh SERIAL status
adb -s SERIAL shell dumpsys wear_service | grep -E 'slot=1[12] '
adb -s SERIAL logcat -d -s WristPulse RustClockHealth | tail
```

The wire build requests RECEIVE_BOOT_COMPLETED to restore active subscriptions after boot. It also checks for active slots after a provider update. Check slot 11 for StepCard and slot 12 for PulseCard in `adb -s SERIAL shell dumpsys wear_service`. Wear OS can choose a system provider if the primary is unavailable. The Rust client filters daily totals from Health Services. StepCard requests no periodic updates and can lag behind a walk until a passive batch arrives. A valid zero displays as 0. Missing or stale data displays as -- on request. The supplied count expires at local midnight. The provider does not open Samsung Health on tap.

The pulse image shows the measurement time. Readings older than six hours are excluded. Both providers suppress newly requested readings while locked. Previously delivered data may remain visible depending on the watch's lock-screen settings. Check the actual locked display before relying on it.

## Rollback

Switch to the previous favorite in the picker before uninstalling any package. The 0.13 and 0.14 faces share the same companion. Switching to 0.13 restores system steps and leaves the companion subscribed to pulse only. The standalone 0.12 face works without the companion. Use it before downgrading the companion.

### Standalone 0.12

After the default build has created the local signer, run the following. The WFF APK installs independently of the native APK. You can also choose Wrist RS from the watch face picker. Note your previous favorite before switching.

```sh
python3 renderer-probe/wff/build.py
adb -s SERIAL install -r renderer-probe/build/wff/wrist.apk
sh renderer-probe/wff/select.sh SERIAL select
sh renderer-probe/wff/select.sh SERIAL status
```

The [Rust exporter](renderer-probe/wff/export.rs) checks the reassembled time strip against all 1,440 frames of the 24-hour clock. The package contains no DEX or native library. It has a separate ID, `dev.watch8.wrist`. Updating the package preserved the favorite on SM-L335F. Provider availability, formatting and lock-screen visibility depend on the watch. The face hides both complications in ambient mode. It displays the provider's pulse text without the native client's age label. Use the picker to switch back to your previous face before uninstalling Wrist RS.

### Hybrid 0.13

Build the default app first for its signing key, then install the provider before the WFF package. The wire build updates the existing dev.watch8.surface app. The second APK is a new watch face called Wrist RS Puls. Keep 0.12 installed for rollback.

```sh
WATCH8_HEALTH=wire python3 renderer-probe/build.py
WRIST_PULSE=1 python3 renderer-probe/wff/build.py
adb -s SERIAL install -r renderer-probe/build/wire/rust-renderer-probe.apk
adb -s SERIAL install -r renderer-probe/build/hybrid/wrist.apk
sh renderer-probe/wff/select.sh SERIAL hybrid
```

The provider needs the same foreground and background sensor permissions as the native app. The default 0.13 pulse slot uses the native provider when available, with system heart rate text as a fallback. The other slot uses system steps. The face remains registered through Wear Services.

### Native app and meter

The native experiment uses a deprecated service. Wear Services blocked its registration on the tested watch. Avoid changing wallpaper roles to activate a WFF face. See [the original instructions](https://github.com/m0stly1/wrist-rs/blob/ffce14a32c9d9769a78e759efe22f27aea73eb4c/README.md) for historical recovery steps.

Launch the menu from either installed companion build.

```sh
adb -s SERIAL shell am start -n dev.watch8.surface/.Menu
```

Open **Rust Watch → Steg + höjd** for the [step counter](renderer-probe/native/meter.rs) and [relative altimeter](renderer-probe/native/readings.rs). **Nollställ** resets both references for this session. Relative height depends on local pressure and can drift with weather.

To restore the debuggable AndroidX fallback after switching to a standalone face, use the same signing key. This removes the custom complication providers from the installed app.

```sh
adb -s SERIAL install -r -d renderer-probe/build/surface/rust-renderer-probe.apk
```

## Isolated health checks

After setting up the build tools, run the isolated fixture on a watch. It feeds synthetic AndroidX points to the production callback in a separate package without sensor permissions. Check the latest log entry for PASS.

```sh
python3 renderer-probe/health-test/build.py
adb -s SERIAL install renderer-probe/build/health-check.apk
adb -s SERIAL shell am start -W -n dev.watch8.healthcheck/dev.watch8.surface.HealthCheck
adb -s SERIAL logcat -d -s WristHealthTest | tail
adb -s SERIAL uninstall dev.watch8.healthcheck
```

For an isolated integration check, build with WATCH8_HEALTH=probe. The APK in build/probe uses dev.watch8.healthcheck, the same temporary package name as the synthetic test above. Remove the synthetic test before installing the probe. Unlike the synthetic test, the probe needs the same sensor, background and activity permissions as the face. Launch dev.watch8.healthcheck/dev.watch8.surface.Probe, check RustClockHealth logs for registration (11), flush (7) and delivery, then launch with --ez clear true to unregister (13) and uninstall the probe. The probe checks a synthetic mixed AndroidX event in memory and stores real readings only in its own private preferences.
