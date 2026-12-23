# Zynkbot on iPhone: what it takes

**Status (2026-12-22): a plan. Nothing is built, and nothing here has been compiled or run.**
An iPhone app can only be built on a Mac, and this was written on Linux. Every statement
about what Apple allows was looked up on the day above and carries its source at the end;
each is to be checked again when the work starts. This page lives on the branch `ios`,
which hangs from `main`. The file names and line counts in it were taken from the
0.9.7-beta3 code on the day above, which `main` does not hold yet.

## What carries over

Zynkbot has three layers. Two of them are shared with every other device.

- **The screens** (React, `zynkbot_rust/src`). The same screens run on an iPhone. They
  already have a phone layout, made for Android.
- **The engine** (Rust, `zynkbot_rust/src-tauri/src`): memory, ZynkSync, the kits, the
  cloud providers, the local model. Shared, with eleven files that hold a branch written
  for Android alone, plus one file (`android_jni.rs`) that is Android's door into the engine.
- **The Android-only layer** (Kotlin, `src-tauri/gen/android`): 45 files, 10,678 lines,
  not counting its 14 files of tests.
  None of it runs on an iPhone. What it does has to be written again in Swift, or done
  without.

Tauri, the framework underneath, builds iPhone apps: `tauri ios init` makes an Xcode
project under `src-tauri/gen/apple`, beside the Android one.

## What has to be bought and set up

- A Mac with an Apple chip. Xcode, Apple's building program, runs only there. It is free.
  For this work: 24 GB of memory or more, and 1 TB of disk. The disk figure comes from
  the Linux desktop, where the Rust build folder has grown to 283 GB over the months:
  224 GB of test and development builds that pile up, 43 GB for Android, 11 GB for the
  release build. It can be emptied at any time. The memory figure is an estimate, not a
  measurement.
- Apple's Developer Program, 99 dollars a year. Needed to put the app on an iPhone for
  more than a few days, for TestFlight (Apple's way to hand a test build to testers) and
  for the App Store.
- Two iPhones to test on (Matt, 2026-12-22: the iPhone 13 Pro as the lower end, and newer
  equipment where that one is too old).
  - **Lower end: an iPhone 13 Pro**, from 2021, with 6 GB of memory. It runs iOS 26 and
    iOS 27, so AlarmKit is there. Everything except the local model is expected to run on
    it. For the local model see "The local model" below.
  - **Upper end: a current iPhone with 12 GB of memory** (in December 2026: iPhone 17 Pro,
    iPhone Air, iPhone 18 Pro). This is the phone the local model is measured on first.
- On the Mac: Rust with the iPhone targets, Node, CocoaPods. Then remote access from the
  desktop, the way the laptop is reached today.

## The engine: what changes

- **The library's form.** `Cargo.toml` builds the engine as `cdylib` and `rlib`. An
  iPhone build needs `staticlib` as well.
- **Where files live** (`db.rs`, `user_identity.rs`, `documents.rs`, `commands/kits.rs`).
  Each has an Android branch for the data folder. The iPhone needs its own: the app's
  private folder, and Apple's Files app for anything the person is meant to see.
- **The local model** (`llm/local_models.rs`, eleven Android branches). Android loads the
  model engine's parts from the APK and runs on the processor. On an iPhone llama.cpp
  runs on the graphics chip through Metal, built in. The phone-sized settings (a 4,096
  token window, unloading when idle) apply to the iPhone too.
- **Reminders** (`todo.rs`, `lib.rs`). Once a minute the engine hands the To-do list's
  times to Android's alarms. The iPhone needs the same handoff to Apple's alarms.
- **Notices** (`response_sink.rs`). A card raised while the person is not looking posts
  an Android notification. Same on iPhone, through Apple's notifications.
- **Opening a file, a folder or a link** (`commands/knowledge_base.rs`, four commands).
- **Two small branches in the chat code** (`commands/chat.rs`, `commands/conversation.rs`):
  which models a phone offers, and a sealed copy of a conversation handed to the Share sheet.
- **Dictation** (`lib.rs`). On Linux and Windows the engine runs Vosk itself; on Android
  Kotlin does. On an iPhone neither applies: see the table.
- **The door from native code** (`android_jni.rs`, 397 lines). It lets the Android side
  ask a question and get the answer spoken with the screen off, without the screens. An
  iPhone counterpart is the same door for Swift. It is needed only if answering with the
  screen off is built.
- **Outside libraries.** Candle (the memory search's model) and SQLite build for iPhone.
  The Vosk library used on computers has no iPhone build in this project. The wake word
  runs on ONNX Runtime, which has an iPhone build.

## The Android-only layer, piece by piece

Lines are Kotlin lines today; they show the size of each piece, not the size in Swift.

| Piece | Kotlin lines | On an iPhone |
|---|---|---|
| "Hey Zynk": listening, the voice check, its training, start after a restart | 3,216 | The hardest piece. See "Hey Zynk" below. |
| Answering by voice with the screen off; Zynkbot as the phone's assistant | 1,563 | An iPhone has no setting that makes another app the assistant. What Apple offers in its place (the Action button, Shortcuts, a spoken shortcut through Siri) is to be explored. |
| Dictation: on the device, and through OpenAI | 1,263 | Apple's own speech recognition on the device takes Vosk's place. The OpenAI path is a network call and carries over in substance. |
| Voice commands | 277 | Carry over once dictation works. |
| Timers, alarms, reminders, their notices | 830 | Apple's AlarmKit, new in iOS 26: an app's alarm rings through silent mode and Focus, like the Clock's. Developers report alarms that ring late on a locked phone; to be tried early. |
| ZynkSync kept alive in the background | 100 | Not possible in the same way. See "ZynkSync" below. |
| Taking in and handing out files (Share) | 339 | A Share extension and the Files app. |
| Barcode scanner and camera | 157 | Apple's camera and barcode reading; no outside library needed. |
| The main window and its seven bridges to the screens | 1,724 | The bridges (`WakeWordBridge`, `VoiceCommandBridge`, `VoskBridge`, camera, barcode, folder picker, paths) become Tauri commands or Swift plugins. The screens call them in 58 places. |
| Files Tauri generates | 1,209 | Tauri generates their iPhone counterparts. |

## Where an iPhone will differ

**"Hey Zynk".** Apple keeps the system's wake word for Siri. An app can listen for its own
words only by holding the microphone open itself, which has to start while the app is on
the screen and shows the microphone indicator the whole time. Whether Apple's review
accepts an app that does this all day is not written down anywhere found; one developer
reports a rejection for using the background audio setting to record. So: "Hey Zynk"
while Zynkbot is open is a safe first step. "Hey Zynk" with the screen off gets a
question to Apple's review team before any of it is built.

**ZynkSync.** An iPhone suspends an app shortly after it leaves the screen, and a
suspended app's open port stops answering. ZynkSync on an iPhone therefore syncs while
Zynkbot is open: it closes its port when the app goes to the background and catches up
when the app returns. The first sync also brings up Apple's "find devices on your local
network" question, which needs a sentence of ours explaining why. A reminder set on
another device reaches the iPhone only at the next time the app is opened.

**The local model.** The phone's own model file is 2.4 GB, and running it takes more than
the file: the conversation so far, the memory search's model and the screens sit beside it.
An iPhone gives one app only part of its memory, and Apple publishes no figure for how
much. What the lookup found are two developers' own measurements, both made with Apple's
"increased memory limit" permission switched on for the app: about 2.2 to 2.3 GB for one
app on an iPhone 13 with 4 GB (2022), and about 6 GB on an iPhone with 8 GB and on one
with 12 GB (2026). No figure was found for a 6 GB iPhone such as the 13 Pro, and none
for an app without that permission. So on the 13 Pro the local model may not load, or
may load and be closed by the system under load; it is not known until measured there.
On a 12 GB iPhone it is expected to fit, which is an estimate from those figures and not
a measurement. Speed is unmeasured on both. To be measured on the real phones, as was
done for the Pixel and the OnePlus. Until then the iPhone version answers through a
cloud provider, and an iPhone on which the local model cannot load stays that way.

**Getting it onto phones.** In the United States an iPhone app reaches people through
TestFlight (testers) and the App Store, both after Apple's review. There is no file to
download and install, as there is for Android.

**Selling kits.** Apple has its own rules for selling digital things inside an app, and
they changed more than once in 2025 and 2026. The lookup found no clear current statement
for the United States. To be read on Apple's own guideline page when kits go on sale;
the decision is Matt's.

## An order of work

Each step ends with something that can be seen on the iPhone.

1. **The Mac.** Xcode, the tools, the developer account, remote access. `tauri ios init`.
2. **The engine compiles for iPhone**, with the local model, dictation and "Hey Zynk"
   switched off for that build.
3. **The app opens.** Typed chat through a cloud provider, memory, the Memory Manager,
   the Grocery list, the To-do list without ringing, the Kitchen. This is the first real
   milestone: Zynkbot on an iPhone, without voice.
4. **ZynkSync while open.** Pairing with the desktop; the local network question.
5. **Dictation and Read aloud**, with Apple's speech recognition.
6. **Reminders, timers and alarms**, with AlarmKit.
7. **The local model** on Metal, measured.
8. **"Hey Zynk" while the app is open.** Then the question to Apple's review team about
   the screen-off case.
9. **TestFlight**, then the App Store's review.

## What is not known yet

- Whether the local model loads on the iPhone 13 Pro's 6 GB, and how fast it answers on
  either test phone.
- Whether "Hey Zynk" with the screen off can pass Apple's review.
- How well AlarmKit keeps time on a locked phone.
- How much of the Android phone layout fits an iPhone's screen without changes (the
  notch, the home bar, the keyboard).
- Apple's current rules for selling kits in the United States.

## Sources (read 2026-12-22)

- Tauri, distributing through the App Store: https://v2.tauri.app/distribute/app-store/
- Apple developer forum, wake-word detection during an active session: https://developer.apple.com/forums/thread/826681
- Apple developer forum, background audio recording: https://developer.apple.com/forums/thread/776949
- Picovoice, speech recognition on iOS (a vendor's guide): https://picovoice.ai/blog/ios-speech-recognition/
- Apple, AlarmKit: https://developer.apple.com/documentation/alarmkit
- Apple, WWDC 2025 session on AlarmKit: https://developer.apple.com/videos/play/wwdc2025/230/
- Apple developer forum, alarms late on a locked device: https://developer.apple.com/forums/thread/825427
- Apple developer forum, a listener after suspension: https://developer.apple.com/forums/thread/802375
- Apple developer forum, a socket server in the background: https://developer.apple.com/forums/thread/750136
- MacRumors, the May 2025 change to the United States guidelines: https://www.macrumors.com/2025/05/01/apple-updates-u-s-app-review-guidelines-epic/
- 9to5Mac, the iPhones that run iOS 26 (iPhone 11 and later): https://9to5mac.com/2025/06/09/ios-26-supports-these-recent-iphones-but-drops-three-models/
- MacRumors, iOS 27 keeps the same list of iPhones: https://www.macrumors.com/2026/09/09/which-iphones-support-every-iOS-27-feature/
- MacRumors, memory of the iPhone 13 models (2021): https://www.macrumors.com/2021/09/15/how-much-ram-in-iphone-13/
- Apple developer forum, memory available to an app on an iPhone 13 (March 2022): https://developer.apple.com/forums/thread/702400
- Apple developer forum, an app's memory on an 8 GB and a 12 GB iPhone (June 2026): https://developer.apple.com/forums/thread/834805
- Apple, the increased memory limit entitlement: https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.kernel.increased-memory-limit
- MacRumors, memory of the iPhone 17 Pro, iPhone Air and iPhone 18 Pro (September 2026): https://macrumors.com/2026/09/09/iphone-18-pro-and-pro-max-ram/
