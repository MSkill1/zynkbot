# Zynkbot Dev Notes

## Android — DO NOT re-run `tauri android init`

`src-tauri/gen/android/` is committed to git and contains hand-edited files (full table in
`docs/architecture_and_development/ANDROID_ARCHITECTURE.md`, section 2):

- `app/src/main/java/ai/containai/zynkbot/*.kt` — 18 hand-written Kotlin files: `MainActivity.kt`
  (activity, permission queue, model unpacking, JavaScript bridges), `WakeWordService.kt`,
  `ZynkAssistantService.kt`, `ZynkAssistantSessionService.kt`, `ZynkAssistantSession.kt`,
  `ZynkRecognitionService.kt`, `NativeVoiceAnswerer.kt`, `OpenAiDictation.kt`, `VoiceCommands.kt`,
  `WakeVerifier.kt`, `WakeVerifierTrainer.kt`, `ScanActivity.kt` and `BarcodeReader.kt` (the barcode scanner of the Scanner kit and the Diet snap-in), `ZynkCore.kt`, `EnvFile.kt`, `SyncForegroundService.kt`
  (the `generated/` subfolder is Tauri's and gitignored)
- `app/src/main/AndroidManifest.xml` — permissions (legacy READ/WRITE_EXTERNAL_STORAGE with
  maxSdkVersion only; MANAGE_EXTERNAL_STORAGE and READ_MEDIA_IMAGES were removed 2026-09-07 for
  Google Play — do not re-add them, files come in through the system picker; USE_FULL_SCREEN_INTENT
  is back since 2026-12-03 for the timer's Stop page over the lock screen, `TimerStopActivity`, which
  is the "alarm" use Play's declaration form accepts; Matt decided to keep it),
  services, the assistant-role declarations
- `app/build.gradle.kts` — dependencies (vosk-android, onnxruntime, CameraX and ZXing core for the barcode scanner), SDK levels (minSdk 26,
  target/compile 36), release signing from `keystore.properties`
- `app/src/main/res/xml/voice_interaction_service.xml`, `res/raw/wake_chime*.wav`,
  `app/src/main/assets/vosk-model/` and `assets/wake-word-models/`

Running `tauri android init` again will overwrite these files with Tauri's defaults,
breaking the foreground service, the ZynkbotShare folder, and the permission setup.
If you need to re-init for any reason, diff first and reapply the changes manually.

## Windows: build and run in RELEASE, not debug

On Windows the app must be built and run in the release profile (`npm run tauri build`, or
`npm run tauri dev -- --release`). A debug build aborts at startup with a UCRT
`is_block_type_valid` assertion (`debug_heap.cpp`): the MSVC debug heap validates every free,
and `libvosk.dll` is built with MinGW, so memory it allocates and frees trips the check. The
release profile does not run that validation, so it launches normally. This is a local
build-mode issue, not a code bug, and does not affect Linux (no library locking, no debug-heap
mismatch).

## Building Android APKs

Must use Android Studio's bundled JDK (system Java 8 JRE won't compile Gradle):

```
JAVA_HOME=~/android-studio/jbr npm run tauri android build -- --debug --apk --target aarch64   # test build
JAVA_HOME=~/android-studio/jbr npm run tauri android build -- --aab --target aarch64            # Play upload
```

A debug build compiles OpenSSL from source (its cache is per profile) and `make` calls
`aarch64-linux-android-ranlib` by bare name, so the NDK's tool folder must be on the path or the
build fails at the end with "aarch64-linux-android-ranlib: not found" (2026-11-04). Check the exit
code and the APK's version stamp before using the output: a failed build leaves the previous APK
in place.

```
PATH=~/Android/Sdk/ndk/30.0.15729638/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH \
  JAVA_HOME=~/android-studio/jbr npm run tauri android build -- --debug --apk --target aarch64
~/Android/Sdk/build-tools/*/aapt2 dump badging <apk> | grep -o "versionName='[^']*'"
```

Two more things only the debug build needs, both handled in the repo (2026-11-04): `Cargo.toml` builds
`llama-cpp-sys-2` as in release even in the dev profile (the NDK's clang crashes emitting debug
info for ggml's ARM `repack.cpp`), and `build.rs` copies `libllama-common.so` into jniLibs for a
debug build only (the debug app library references it; the release one does not). The debug APK
is about 1.4 GB (the app library is 620 MB unstripped), so over wireless ADB it takes 20 to 25
minutes to arrive; `adb push` it to `/data/local/tmp` and `pm install` from there rather than
`adb install`, which shows nothing while it waits.

Sign a debug build with the debug keystore (release builds are signed by Gradle from `keystore.properties`):

```
~/Android/Sdk/build-tools/<version>/apksigner sign \
  --ks ~/.android/debug.keystore --ks-pass pass:android \
  --out /tmp/app-signed.apk <unsigned.apk>
```

## Zynkbot share folder (Android)

Since 2026-09-19 the share folder is Zynkbot's own storage location: `filesDir/ZynkbotShare`
(`/data/user/0/ai.containai.zynkbot/files/ZynkbotShare`), published to the system by
`ZynkShareProvider.kt` (a `DocumentsProvider`, authority `ai.containai.zynkbot.share`). It
appears as "Zynkbot" in the Files app drawer and in any app's file picker; `ShareReceiverActivity.kt`
puts Zynkbot in every app's Share menu. Every file that enters is written by this process, so
Zynkbot owns it and the Rust scan reads it by plain path. No storage permission is declared or
needed. Before that date the folder was `Download/ZynkbotShare`, where files other apps placed
were invisible under scoped storage (KI-015); `MainActivity.migrateOldShareFolder()` moves the
files we own out of it once. The location is not a media folder: images in it do not appear in
the gallery unless the user accepts the "add to gallery" offer after a download
(`AndroidPaths.saveToGallery`, which copies into `Pictures/Zynkbot`).

## CI

The `release-android` job in `.github/workflows/release.yml` works: on a `v*` tag it builds the
APK with `tauri android build` and attaches `Zynkbot_<version>.apk` (signed with the release key
from the repository secrets) to the draft release, beside the desktop installers from the
`release` job. Verified on v0.9.6-beta5, 2026-10-27 (the KI-034 note that it could not work is
history). The desktop job creates the release as a draft, pre-release when the tag contains
"beta"; publishing is a `gh release edit --draft=false` by hand, after the notes are set.
