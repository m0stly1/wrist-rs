# wrist-rs history

[Project overview](README.md) · [Build guide and rollback](BUILD.md) · [System service experiments](system-services/README.md)

Version numbers refer to watch builds. The Cargo package version tracks the host test harness separately.

## 0.14 · Wrist RS Steg

Moved daily steps from the Samsung Health complication to our own short-text provider. Steps and pulse share a passive registration. Rust reports changes separately so a step update can leave the pulse image alone. A cached count expires at local midnight. Missing data and a valid zero have distinct displays.

Verified both providers on the Watch8, switched to 0.13 and back, and observed registration recover after a companion update. The screen showed zero on the charger. Walking, cold boot and midnight checks remain open.

## 0.13 · Wrist RS Puls

Added a Rust-rendered 224 × 72 pulse image with the measurement time. Wear OS caches the image. Steps still use the system provider. Changing faces did not always trigger deactivation, so the client also checks the wallpaper ID on a change broadcast and on passive delivery. [Source at 0.13](https://github.com/m0stly1/wrist-rs/tree/9284427e4f26dc446cff1ac54d30c0d40505dbd1)

## 0.12 · A registered Wear OS face

Moved clock drawing into Watch Face Format (WFF). Rust exports the glyphs and checks all 1,440 times. This APK contains neither DEX nor a native library. Updating it preserved the selected favorite on SM-L335F. Both health fields use system providers. [Source at 0.12](https://github.com/m0stly1/wrist-rs/tree/311166623a9e7cab00a4b019f7506e540bae5202)

## 0.11 · One engine for two wallpaper roles

A shared native engine handled the home and lock wallpapers. Wear Services still retained the previous favorite and could restore it. Setting both roles while Wear Services expected WFF caused ten retries on the test watch. This led to the registered design in 0.12. [Archived experiment and recovery](https://github.com/m0stly1/wrist-rs/blob/ffce14a32c9d9769a78e759efe22f27aea73eb4c/README.md)

## 0.10 · A smaller passive client

Replaced the AndroidX client library in the experimental build. Rust encodes requests and parses the two passive data types. Java handles service binding, Parcel framing and callbacks. The service on the watch still supplies the data. [Source at 0.10](https://github.com/m0stly1/wrist-rs/tree/a36e012864c61dced2cf76670e28f62a7b60e6e2)

## 0.9 · Passive sample filtering

Rust selects the latest samples in a batch and combines writes into one preference revision. A valid cached pulse avoids a startup flush. A new measurement with unchanged BPM still updates its timestamp. The default build retains this AndroidX implementation for comparisons. [Source at 0.9](https://github.com/m0stly1/wrist-rs/tree/3238064c0fcc6ecd042af11571217f3574397e69)

## 0.8 · Partial redraws

Moved frame scheduling into Rust and enabled R8 optimization. On a 480 × 480 display a battery-only or step-only change requests a 480 × 14 strip. Android may expand it to a full frame. Tests compare partial updates with full redraws and check a 400-year calendar cycle. [Source at 0.8](https://github.com/m0stly1/wrist-rs/tree/2d956396610769e7ac9db1869c0713025d464b59)

## 0.7 · Steps and relative height

Opening the meter increased step-counter subscriptions from one to two and barometer subscriptions from zero to one. Both returned to baseline when the watch went idle. Pressure changes can reflect weather as well as movement. [Source at 0.7](https://github.com/m0stly1/wrist-rs/tree/f2709768296ce677b4cad9f1e83cad3f5a234fde)

## 0.5–0.6 · Direct surface rendering

The native renderer started drawing directly into an Android window. Removing one 480 × 480 RGBA bitmap freed 921,600 bytes of app-owned pixel storage. Android still manages display buffers. Dependency shrinking landed in the same build, so the APK reduction cannot be attributed to rendering alone.

## Measurements

Signed development builds in bytes. The early versions packaged the native face and health client together. Version 0.14 separates the companion from the WFF face. Sizes can vary with signing and tooling.

| Build | APK bytes | App-owned full-frame buffers |
| --- | ---: | ---: |
| 0.5 | 3,449,507 | 1 |
| 0.6 | 193,202 | 0 |
| 0.7 | 197,298 | 0 |
| 0.8 | 148,146 | 0 |
| 0.9 | 152,242 | 0 |
| 0.10 | 45,746 | 0 |
| 0.14 companion | 53,938 | — |
| 0.14 WFF face | 17,806 | — |

| Client experiment | 0.9 AndroidX | 0.10 Rust + Binder |
| --- | ---: | ---: |
| DEX bytes | 279,356 | 43,512 |
| DEX classes | 264 | 25 |
| ARM library bytes | 17,932 | 21,224 |

DEX and ARM sizes refer to uncompressed files inside each APK. These figures measure storage. They do not establish resident memory, CPU time or battery life.
