# Zynkbot Development Roadmap

**Last Updated:** October 2026
**Current Version:** v0.9.6-beta3 (Android + Desktop open beta)

This roadmap outlines planned features and enhancements. Timelines are estimates and subject to change based on community feedback and development priorities.

---

## v0.9.5 — Offline Voice + Wake Word + Timer

**Status (2026-09-09):** Parts 0–2 shipped on the `voice`/`memory` branches: Vosk offline dictation; "Hey Zynk" wake word running natively through the Android assistant role (openWakeWord models in a foreground service, defaults ON); timer, alarm and stopwatch handled locally by clock-app intents before any model call. Part 3 (voice memory query) works through the ordinary hands-free path, since a spoken question recalls memories like a typed one. The section below is kept as the original plan; where it names Porcupine, AlarmManager or "default OFF", the build did otherwise.

**Goal:** Fully offline voice input on all platforms (Linux, Android), "Hey Zynk" wake-word detection, and a working timer/alarm as the first concrete wake-word action. Also includes voice memory query ("What do I know about X?").

### Part 0 — Vosk offline dictation (prerequisite, ships with v0.9.5)

- Replace OpenAI Whisper (API-dependent) with [Vosk](https://alphacephei.com/vosk/) for fully on-device transcription on all platforms.
- **Linux/Desktop:** Use the `vosk` Rust crate (C FFI wrapper). The existing mic button routes through a new `transcribe_audio` Tauri command. **This fixes dictation on Linux** — previously broken because it required the OpenAI API; Vosk works fully offline.
- **Android:** Vosk Java SDK via Kotlin bridge in `MainActivity.kt`, same interface as `AndroidPaths`. Replaces the current Whisper API call on Android.
- Vosk model (~50MB English) shown as a downloadable item in the model management UI alongside the three LLM models. Same model file works on all platforms.
- ⚠️ **Known issue — Windows (KI-019, must fix before v1.0):** Vosk offline dictation does not work on Windows. The earlier diagnosis here — that `libvosk.dll` is "not yet bundled" — was wrong: `install.bat` already downloads the prebuilt `vosk-win64-0.3.45` SDK, and `START_ZYNKBOT.bat` already adds it to `PATH`. The real cause is that Vosk is **compiled out** on Windows by four gates (the `vosk` crate is a Linux-only dependency in `Cargo.toml`, the `build.rs` linker flags are Linux-only, `mod vosk_desktop` is Linux-only, and the recording commands return an error stub off-Linux). Two supporting defects: `install.bat` extracts only 2 of the 5 files the MinGW-based SDK needs, and the download has no retry and fails with a single easily-missed warning. OpenAI Whisper (cloud) is the current fallback, which means the offline-first guarantee does not hold on Windows. See KNOWN_ISSUES.md KI-019 for the full fix plan.
- ⚠️ **Known issue — Memory ID missing on Android:** When opening a memory in the Memory Manager on Android, the memory ID number is not displayed. The ID is shown correctly on desktop. Likely a conditional render or CSS issue in the memory detail view.
- Android Enter key no longer sends — Enter = line break on Android (send via button only), preserving multi-paragraph input. Desktop behavior unchanged.

### Part 1 — Wake-word detection

1. Integrate an on-device wake-word engine (e.g. Porcupine/Picovoice, or an open alternative) trained on "Hey Zynk" — check current licensing terms for custom wake words before committing (free tiers often limit custom phrases).

2. App-level only — NOT an OS modification. No GrapheneOS/AOSP fork, no system-level audio hook. Works identically on stock Android and GrapheneOS.

3. Implement as an Android background/foreground service:
   - Default OFF — always-listening should be opt-in, not default (matches the project's privacy posture).
   - On detection: brief chime/visual confirmation (so the user knows it heard them), then capture the following speech via Vosk.

4. Battery/lifecycle testing — this is the real risk, not the detection model itself:
   - Service survives being backgrounded, isn't killed by Android's process management.
   - Measure real battery drain over a full day of always-listening.
   - Confirm behavior when the phone is locked.

### Part 2 — Timer/alarm (the first wake-word action)

**Status 2026-10-25 (branch `timer`):** Zynkbot's own timer, alarm and stopwatch shipped: exact alarms (`setAlarmClock`) with the user-granted "Alarms & reminders" permission, a 30 s ring with the spoken line, several at once, chips above the message box and notifications with Cancel, check/cancel by voice, reboot-safe; clock app only as the fallback. Item 8a and KI-061 (#29) closed. Items 5 and 6 below were done without a model call: the parser is regular expressions in both the Kotlin and the page.

5. Add a lightweight intent-check step: after wake-word capture (or from any typed/dictated input), ask the model whether the message is a timer/alarm request and extract the duration as structured output (e.g. `{"is_timer": true, "duration_seconds": 600}`).

6. Android: implement via `AlarmManager` (`setExactAndAllowWhileIdle` or `setAlarmClock`) + completion notification with sound, fires even when backgrounded. Requires `SCHEDULE_EXACT_ALARM` permission (Android 12+) — add explicit grant request flow.

7. Zynkbot confirms in chat when the timer is set ("Timer set for 10 minutes").

8a. **"Hey Zynk, check timer"** (Matt, 2026-10-14, from using Siri's equivalent): answer aloud with the time left. Not possible against the clock app, which has no query API; it needs the in-app timer of KI-061, after which "check timer", "how long is left" and "cancel the timer" are one parser line each.

8. Test background-execution edge cases: wake word fires while backgrounded → timer set → phone locked → timer still fires correctly.

### Part 3 — Voice memory query

9. Intent: "Hey Zynk, what do I know about X?" — extract the subject, run a memory search, speak + display the top results.
   - Reuses the same intent-parse step from Part 2.
   - Speak response via TTS (Android TTS API / desktop speech synthesis).
   - Displayed in chat as a normal assistant turn so the answer is browsable.

### Part 4 (future) — "Send" voice command in wake-word flow

After wake-word recording, support "send" or "send that" as a terminal command to submit the transcribed text without the silence-detection auto-send. Requires distinguishing the send command from the message body mid-stream, which adds non-trivial parsing complexity. Deferred until the silence-detection flow is stable and user-tested.

**Sequencing note:** Ship Vosk (Part 0) first — it's a prerequisite for reliable wake-word + dictation. Then wake-word + timer as one working slice. Voice memory query follows using the same infrastructure.

**Effort estimate:** Part 0 (Vosk) is the bulk of the engineering (platform wiring). Parts 1–3 are medium; the real time cost is background-service reliability and battery testing on Android hardware.

### ~~Pre-release gate — Wake-word 5-minute limit investigation~~ (resolved 2026-09-07)

No five-minute limit exists in the native pipeline; the observation came from the old WebView wake path, which needed the page awake. The only five-minute constant in the code today is the back-off window after repeated false triggers. Original note kept below.

The wake-word service appears to stop detecting after ~5 minutes of inactivity. Currently attributed to "Android hardcoding a security limit" — this is not accurate, since wake-word inference is fully on-device with no remote attack surface. Likely candidates: Android Doze/background-service throttling, or a deliberately-written cooldown in the app's own code. Investigate the actual code path (WakeWordService, PARTIAL_WAKE_LOCK lifecycle, AudioRecord behavior under Doze) before treating it as an OS constraint. May overlap with "Bug D: Android wake word does not trigger with screen off" — diagnose together.

### Pre-release gate — Power audit (Android)

**Moved 2026-10-23:** never run for v0.9.5; it is now part (1) of the v1.0 "Performance and power gate before the tester round". The method below still applies.

Before v0.9.5 ships, profile the wake word service's battery impact on a real device with the screen on and no active conversation:

- **Tool:** Android Studio Energy Profiler (CPU, radio, and wakelock tabs) while `WakeWordService` is running.
- **Measure:** CPU% from ONNX inference loop (3 models, 12.5 cycles/sec); `AudioRecord` wake-lock hold cost; background baseline vs. service-active delta.
- **Acceptance bar:** Wake word service should account for <5% battery drain per hour of idle listening. If the inference loop is the culprit, quantize or swap to INT8 ONNX models. If `AudioRecord` is the culprit, investigate whether increasing `CHUNK_SAMPLES` (trading latency for CPU budget) reduces drain without meaningfully hurting detection latency.
- **GrapheneOS note:** Run the same audit on GrapheneOS — its background scheduling may throttle the service differently. If GrapheneOS-specific behavior makes the service unreliable or dramatically worse on battery, escalate before deciding whether GrapheneOS remains a supported target.

---

## Obsidian Vault Integration (was the plan for v0.9.6; 0.9.6 shipped on 2026-11-03 without it, see CHANGELOG.md)

**Status:** Not started, unscheduled.

**Goal:** Export Zynkbot's memory graph as a human-readable, navigable Obsidian vault — making the "closer in spirit to Obsidian than to a chatbot" comparison literal and working.

**Why simpler than any API-based integration:** Obsidian has no API and no server — a vault is just a folder of plain Markdown files on disk, watched and rendered by Obsidian's UI. Zynkbot reads/writes directly into that folder using ordinary filesystem operations, the same pattern already used for the local knowledge base. Nothing talks to Obsidian's internals, so there is no risk of Obsidian updates breaking the integration.

**Design decision:** Zynkbot's SQLite memory graph is the single source of truth. The Obsidian vault is a generated, human-readable projection of it — not a second canonical store. Rich relationship metadata (confidence, type, timestamps) goes in YAML frontmatter; the note body stays clean prose with `[[wikilinks]]` for relationships.

### Scope

**Do first within this release — simpler than Proton Calendar/Drive (no Android intents, no file-format hand-off protocol) and more thematically central to the product's positioning.**

1. **Vault path setting** — user points Zynkbot at their vault folder (or a subfolder, e.g. `Vault/Zynkbot/`).

2. **One-way export (v1):** each memory becomes an individual `.md` file.
   - Filename: memory title, sanitized for filesystem safety.
   - Frontmatter: id, namespace, created date, confidence, source.
   - Body: memory content in prose.
   - Relationships rendered as `[[wikilinks]]` with type noted inline (e.g. "*(contradicts)* [[Lives in New York]]").

3. **Sync trigger:** export on memory creation/update, OR a manual "Export to Obsidian" action — decide based on whether continuous writes while Obsidian has the vault open causes file-lock friction in testing.

4. **Voice/dictation path:** "note this in Obsidian" — dictate → write directly as a new `.md` file. Simpler than any Proton hand-off since there's no OS intent involved, just a file write.

**Effort estimate:** Small for one-way export — mostly formatting/templating work on data Zynkbot already has.

**Two-way sync (v2, later):** watch the vault folder for edits and reflect meaningful changes back into Zynkbot's memory store. More complex (conflict resolution needed) — explicitly deferred past the first version. File as its own future roadmap item.

---

## v1.0 — Stable Release: Desktop + Android, with an on-device model (target January 2027, no day named; Elder Mode moved to v1.1 2026-10-22)

**2026-11-28 (Matt):** the AARP declined to hear the pitch, so the 7 January date is no longer a fixed deadline. The scope stands; the order is quality first. Training Sophro's successor (a different base model) can happen whenever it fits.

**2026-12-27 (Matt: "the January 7th date is no longer in effect ... we do want to get it out in January"):** the target is January 2027, with no day named. Version 0.9.7 was released on this day and is closed: it gets a patch only for a major fault. The builds from the `v1` branch are named 1.0.0-beta1 from here on.

**2026-12-26 (Matt: "make a note of the model's errors for when we are going to do the model retraining"): what to train Sophro's successor on.** The memory check (`labs/memory_check`) had Sophro write memories from 250 made-up messages about a made-up person, and counted where its own judgment went wrong. These are not chased in Sophro itself; they are the targets for the next model's training data, and the same check is the yardstick for it.

- **It lists nothing for a message that holds a fact.** 33 of the 250 messages left no memory because the model returned an empty list.
- **It keeps half of the standing instructions.** 4 of 8 messages such as "I want short answers without preamble." were kept as an instruction for later replies.
- **It calls lasting facts passing.** A passing fact (an errand, where something is parked today) leaves recall two weeks after its day. Sophro said "passing" for 25 lasting facts. The app now refuses the mark for anything that had already happened, which took 6 of them back; 19 remain. It marked 13 of the 17 facts that really are passing.
- **It sees contradictions that are not there.** Of 17 cards that ask "which one is right?", 13 were raised between two facts that do not contradict each other; 4 of the 6 facts that really replace an older one were marked.
- **What it writes is found less often.** The 94 test questions were given 62 of the 110 memories they need from Sophro's store, against 79 from the same facts written by hand and searched the same way. 20 of the missing ones were never written.

The numbers are from the run of 2026-12-26 with the wording and rules of that day; the cloud models' numbers for the same messages stand in the lab's page.

**Where it starts from (2026-11-03):** 0.9.6 is released and on `main`, tested as a fresh install on four devices, with the on-device model (Sophro), the taught wake-word verifier, cloud backup with keys and voice profile, and Zynkbot's own timers and alarms. The items struck through below were closed by it.

**Scope as of 2026-10-07 (Matt):** v1.0 is complete when the sync refactor has passed the manual and tester rounds, the must-do items below are done, the Kitchen kit ships, and a local model runs on the phone. Target date for all of it: **7 January 2027** (changed on 2026-12-27 to January 2027, with no day named). **2026-10-22 (Matt):** Elder Mode is v1.1 in full, not a first form in v1.0; v1.0 is the original project complete — a phone that runs its own model — and 1.1 is Elder Mode built on it. The Secure Vault, ZChat notifications, photo attachments and the like stay on the list and are picked up if time allows; each is about a day. Elder Mode is a simplified UI, so nothing is added to the main UI without need (no "background sync" button: the setting lives in Android Settings → Apps → Zynkbot → Battery).

**Focus:** Ship what's built. Most core features are complete. This version closes the remaining gaps and promotes Android from internal testing to public release.

### What's Complete

- Multi-model chat (Anthropic Claude, OpenAI, xAI Grok, Mistral, local Ollama)
- Semantic memory system with relationship graph, contradiction detection, namespace support
- ZynkSync cross-device sync with mTLS authentication
- ZynkLink peer-to-peer file sharing
- ZChat device-to-device messaging
- Ensemble mode (parallel multi-model queries with synthesis)
- Knowledge Base with RAG (PDF support, full-text search)
- Snap-in architecture (Therapist proof-of-concept)
- Containment modes (Guardian, HIPAA, Child, Sovereign — proof-of-concept layer)
- Conversation history with hash-chain integrity
- Memory Manager UI
- Camera/image input on Android
- Android app on Play Console (internal testing)
- Offline voice dictation via Vosk on Linux and Android (v0.9.5-beta1)

### Pre-v1.0 Decision — Monetization, distribution, and the zero-trust constraint

This needs to be resolved before Play Store launch. The core tension:

**Zynkbot's identity is zero-trust** — the user's API key goes directly to Anthropic/OpenAI. Matt never touches conversation data. This is not a promise; it is a technical guarantee. A government subpoena to Matt returns nothing. A breach of Matt's infrastructure exposes nothing.

**The distribution problem** is that "bring your own API key" is friction that blocks most mainstream users. The natural solution — a proxy where Matt holds a shared API key and bills users via Stripe — technically puts Matt in the middle of every conversation. Even if the proxy is stateless and never logs, it receives plaintext messages at the network layer before forwarding. That breaks the zero-trust guarantee and contradicts Zynkbot's core positioning. Users would have to trust Matt, not just their chosen AI provider. Given Zynkbot's privacy-first audience (GrapheneOS users, etc.), this reputational cost is real and legal exposure is non-zero.

**Why "opt-in transparency" is not sufficient** — even clear disclosure ("by subscribing, your messages route through Zynkbot's servers") doesn't eliminate the liability. The question isn't whether users consent; it's whether Matt wants to be in a position where he *could* be compelled to produce conversation data.

**Options ranked by zero-trust preservation:**

1. **Guided API key onboarding** *(zero-trust preserved)* — walk users through getting their own key during first-run setup. Zynkbot links to the provider's key page, user pastes it in, done. Reduces friction without introducing a middleman. Can be polished into a one-minute flow. This is the recommended path for v1.0.

2. **Signal-style transparent proxy** *(partial)* — proxy code is public (Zynkbot's already is), stateless with no logging, reproducible server builds, public audit policy. Reduces trust requirement but does not eliminate it — the proxy still receives plaintext. Signal can do this because their E2E encryption means the server never sees message content even in transit. Zynkbot would need a similar cryptographic design to make this claim honestly, which is a significant architecture investment.

3. **Subscription funds user's own key** *(zero-trust preserved, operationally complex)* — user subscribes, Matt's backend programmatically creates a key in the user's name on their provider account (OpenAI supports this via Projects API; Anthropic does not). User's key, user's account, Matt never in the loop. Operationally messy and provider-dependent. Worth revisiting if OpenAI's API key management matures.

4. **Shared proxy with full opt-in disclosure** *(zero-trust broken, maximum friction removed)* — only viable if offered as a clearly-labeled convenience tier alongside the zero-trust self-key path. Never the default. Not recommended for v1.0.

**Recommended resolution for v1.0:** Ship with polished guided key onboarding (option 1). Revisit subscription model post-launch once there is user feedback on how much the key setup actually blocks adoption in practice.

**Before anything is sold (Matt, 2026-12-11):** three accounts are finished first, and they are Matt's to finish: the payment account (Stripe), the account the backup service runs on (Cloudflare), and the account that emails sign-in codes (Resend). Until then the page for buying is not published and the app sells nothing.

**Sales tax (decided 2026-12-16, Matt: "put it on the roadmap before we go live with the paid service"):** before the paid service takes its first real payment, its payments go through Stripe's Managed Payments. Stripe is then the seller of record: it adds the tax where one is owed, registers for it, files it and pays it, and it answers refund requests and disputes. The payment page says "Sold through Link", and the buyer's card statement begins with Link's name. To do at the opening, in this order: switch it on in the payment account (Stripe reviews the account first), give the product its tax code, mark the service's checkout as a managed payment (one parameter; subscriptions already start at Stripe's checkout, which it requires), try a payment on the practice side, then make one real payment. To settle then: whether the tax is added on top of the amount the app shows or taken out of it, and the app's own line about who the seller is.

**When the paid side opens (Matt, 2026-12-23):** later, once there are enough test users. It is not one of the steps to version 1.0.

**Bitcoin as a way to pay (Matt, 2026-12-23: "I'd like to offer Bitcoin as a payment option"; for later, not designed).** Stripe, which takes the card payments, takes no Bitcoin: its crypto payments are for stablecoins only, in a preview for a limited set of US businesses (its documentation, read 2026-12-23). So Bitcoin is a second route beside Stripe. Two kinds exist: a server of our own running BTCPay Server (free software, nobody in between, a small rented server to keep up), or a payment company that takes a percentage and can pay out in dollars. To settle before building: a wallet cannot be charged again each month, so Bitcoin fits the one-time kits and a year paid ahead better than a monthly subscription; the sales tax that Stripe's Managed Payments handles for card sales is not handled for a Bitcoin sale; and how Bitcoin received is booked is a question for an accountant. In the app nothing changes: the service marks the account as paid, whichever way the money came. Matt, the same day, on the monthly subscription: it can be paid in Bitcoin all the same, with a reminder inside Zynkbot before the paid month ends and a few steps to pay each time ("they will have to hit a couple steps to pay their bill each month if they want to use Bitcoin"). Later that afternoon he settled how the two are offered: the page for paying in Bitcoin starts on the year paid ahead, and a checkbox switches to paying by the month. The page says why the year comes first: every Bitcoin payment carries the network's own fee, so one payment costs the person less than twelve small ones ("you're trying to save them money on multiple little transactions").

**Payments, thinking ahead (Matt, 2026-09-13; not decided):** the first paid thing could ship with the first store version and be the *optional* hosted backup — a small monthly amount, price to be discussed, entirely optional and consistent with zero-trust because the backup is encrypted on the device before it leaves. Once snap-ins arrive: a seven-day free trial, then an in-app purchase. Both need a payment path — Stripe with a card kept on file — and the store rules decide where it can live: Google Play requires its own billing for in-app digital purchases (with the current US external-payment exceptions), so the Stripe path may be desktop-and-web while the phone uses Play Billing. No account is required for anything free; the purchase is the only contact with ContainAI. Open questions for when this is scheduled: price of the backup, whether a trial needs an account, and how a purchase on one device unlocks the others (the encrypted backup already carries a key; a signed license file synced over ZynkSync is the obvious shape).

**Free trial (decided 2026-12-06, Matt):** every paid kit and snap-in is free for 7 days from the day it is first switched on. No card and no account; the start day is a setting (`kit_<id>_trial`) that travels to the user's other devices like the switch, so a second device does not start a second trial. `kits::access` gives free, beta, owned, trial (with days left) or ended; an ended kit is off whatever its switch says, keeps its data, and its check opens the code box. No day is written while `KIT_STORE_LIVE` is false, so the beta uses up nobody's trial; a kit already on when the store opens starts counting then. Known limits: a single device wiped and reinstalled starts again, and after the trial a snap-in asks for a code like a kit, because the subscription check is not built. **Prices (decided 2026-12-03, Matt):** Kitchen is a one-time purchase, as later kits will be; the Diet snap-in is paid by the month or the year; founding testers free for life; prices may rise later, never drop. The amounts are shown in the app and are not written in these documents (Matt, 2026-12-11). **Order of work (2026-12-03):** beta2 ships the kits; the Diet snap-in (calorie and macro log, food lookup by name and barcode via Open Food Facts and USDA, monthly subscription) is the first snap-in and goes into beta3, shipping in v1.0 if it clears the bench and a tester round; a meal-prep week plan goes into the Kitchen kit, not the snap-in; the therapist snap-in is not for v1.0.

**Later kits (ideas, 2026-12-03, Matt):** a **Sleep kit**, one-time: a dated log filled by talking (bedtime, waking, how the night went, coffee and screens), "how have I been sleeping" and the patterns behind the good nights in plain words, a wind-down line at a set time with the alarms already there; no watch or health-data reading in its first form. Rests on the dated-event memory work the Diet snap-in does first, so it comes after Diet.

**Snap-ins made by others (Matt, 2026-12-11; intended, not built):** anyone may build a snap-in and give it away or sell it. A paid one is sold through Zynkbot's store, with Zynkbot as the platform, and ContainAI keeps a small percentage of each sale; the number is not set. Written out in `docs/snap_ins/personal_snap_ins.md`, "Build your own, and sell it if you like". It waits on the plug-in system and on the store.

**Product tiers (decided 2026-09-07, Kitchen moved to paid 2026-12-03):** the core app is free and complete and includes the Grocery kit; the Kitchen kit is the first paid kit and the others follow it as one-time purchases (never a subscription to use your own kitchen); purchase on containai.ai with Stripe, a code from the thanks page entered on the Kits page, checked once with ContainAI's code worker (`labs/kit_store`); until the store is live the paid kits are free in the betas (`kits::KIT_STORE_LIVE`); professional snap-ins are monthly subscriptions; Parenting/Elder modes and enterprise deployments sit above that. None of it touches the zero-trust design: a kit is data the app applies locally, and the only interaction with ContainAI is the purchase itself. See `labs/kits/KITS_DESIGN.md`.

### Remaining for v1.0

**Sorted on 2026-12-23 (Matt: "go ahead and sort those 50 into the 3 piles").** The fifty entries that were open in this list are now in three places. Eleven stay here, as needed for version 1.0. Twenty-eight are under "Moved out of the v1.0 list on 2026-12-23" below, because they are new features and version 1.0 is what exists today (Matt, 2026-12-11). Eleven are done or settled and stand with the entries finished earlier, under "From the v1.0 list: done or settled". No entry was deleted and no entry's own text was changed; a dated note in italics was added where the state had changed. Later the same day the language switch moved from here to the pile below (Matt: "Right now, keep Spanish in 1.1."), which leaves ten here and twenty-nine there.

**Also before version 1.0, described in their own sections or here:** the release 0.9.7, the next public release (beta 3 is with the testers); "Keeping track of what gets used in the kitchen" (Matt, 2026-12-23: go ahead; the dates on perishables and "Still there?" were built that day); Zynk Bridge (its first shape was put to Matt on 2026-12-23: "Yes, this is the right shape to the bridge to begin."; it is offered once the beta is over); and two removals (Matt, 2026-12-23: go ahead): the one-time pass that annotates memories stored before the pipeline of 2026-10-24 (`enrich_memory_backlog`), taken out that day, and the code for a backup to a person's own Cloudflare storage, which Zynk Backup replaced.

**Not a step to version 1.0 (Matt, 2026-12-23):** opening the paid side. It comes later, once there are enough test users.

- **Decide the Stop-in-the-conversation trial before 1.0** *(Matt, 2026-11-10 and 2026-11-12)* — Stop moved from the button grid onto the reply itself in `a952d0f`, with the phone layout fixed in `f6c93e3`; both are single commits so the change can be taken back alone. Matt likes it so far. If it turns out not clearly better, or gets complicated, it goes back to the button and the idea moves to v2; it is not needed for 1.0.
- **Find out what is behind tester Mike's two open reports, starting by asking him** *(Matt, 2026-12-20; before 1.0)* — GitHub issues 38 (Zynkbot did not use a standing instruction that was still in his Memory Manager) and 39 (his devices showed different counts after the sync was removed and added again). Both were made on 0.9.7-beta2, and much has changed since, the sync above all, so either may be gone already. First step: Matt asks him what he sees once he has beta 3. Nothing is reproduced, measured or changed for them before his answer.
- **Manual review of all documentation on the website and in `docs/` by Matt before release** *(Matt, 2026-10-25; a release gate)* — Months of Claude-written updates to the docs that Matt has not read, including the 2026-10-25 rewrite for the memory pipeline. Read every page for claims the code does not support (hallucinations), stale numbers and stale paths before anything is published as 1.0. Not before the next beta; the beta notes are reviewed separately.
- **Google Play readiness** *(deferred to the 1.0 candidate — Matt, 2026-09-17: nobody downloads from Play yet; allow a 2–3 week runway when the time comes — a personal developer account needs 12 opted-in testers on a closed track for 14 days before production, and the foreground-service declaration review takes days)* — Google Play is the short-term distribution target. Audit of the Sep 3 release build (2026-09-07) against current Play requirements; each item is a rejection if left as is: *(2026-12-23, Matt: once 0.9.7 is out, a testing service supplies the twelve testers for the fourteen days)*
  1. **App Bundle, not APK** — Play does not accept APK uploads for new apps. Produce an `.aab`; Play then splits per ABI, which takes the download from the 334 MB universal APK to roughly 120 MB (arm64 slice, small Vosk model included), under the 200 MB base-download cap. A larger Vosk model would break the cap, so it stays an optional in-app download rather than a bundled asset.
  2. ~~**16 KB memory-page alignment**~~ ✅ *(build33, 2026-09-07: vosk-android 0.3.75, onnxruntime-android 1.29.0; all five arm64 libs verified 0x4000 on a local NDK 30 build. The CI release workflow was still pinned to NDK 27 until 2026-09-09; it now uses NDK 30. Re-verify the first CI-built release with `llvm-readelf -l`.)* — mandatory since 2025-11-01 for apps targeting Android 15+ (we target 36). All five native libraries in the release APK are 4 KB-aligned: `libapp_lib.so` (build with NDK 30, already installed, or add `-Wl,-z,max-page-size=16384`), `libvosk.so` (vosk-android 0.3.47, a 2023 artifact — newer release or rebuild from source), `libonnxruntime.so` / `libonnxruntime4j_jni.so` (1.20.0 — upgrade), `libjnidispatch.so` (JNA, pulled in by Vosk — upgrade). Verify with `llvm-readelf -l`: every `LOAD` segment must show `Align 0x4000`.
  3. ~~**Drop `MANAGE_EXTERNAL_STORAGE`**~~ ✅ *(build34, 2026-09-07)* — The Knowledge Base on Android already lived in the app-private folder; all-files access only served the ZynkbotShare scan. Removed the permission and its prompt; documents now enter the KB through the system picker and a Kotlin copy (`copyToKnowledgeBase`), and ZynkbotShare through the existing "Add file" picker. Closes KI-015.
  4. **Foreground service declarations** — the `microphone` and `connectedDevice` service types each need a Play Console declaration with a written justification and a short demo video. Not code; prepare before upload.
  5. ~~**Remove `USE_FULL_SCREEN_INTENT`**~~ ✅ *(2026-09-07)* — Play restricts it to alarm and calling apps. The native assistant path answers without opening the app, so drop the permission, `ensureFullScreenIntentPermission()` in `MainActivity`, and the full-screen intent on the fallback notification in `WakeWordService` (keep the tap-to-open notification).
  6. ~~**Remove `READ_MEDIA_IMAGES`**~~ ✅ *(2026-09-07)* — photos come through the system photo picker, which needs no permission; the only remaining reference is the permission prompt in `MainActivity.FolderPickerBridge`.
  7. ~~**AI-generated content policy**~~ ✅ *(build36, 2026-09-07)* — a Report button under every reply and in System Controls builds a local problem report; confirm against the policy wording at submission.
  8. **Data safety form and privacy policy URL** — required for every listing. Declare the optional cloud calls (OpenAI, Anthropic, xAI, DuckDuckGo search), local-only storage, no accounts, no analytics.
  9. **Closed-testing track first** — upload the tester build here. On personal developer accounts created after 2023-11-13, Play requires 12 opted-in testers for 14 continuous days before production access; the tester lineup satisfies that.
  Then promote from closed testing to production.
- ~~**The lists of cloud models keep themselves up to date**~~ ✅ *(built 2026-12-31, Matt: "Start with the model lists."; `cloud_models.rs`, `labs/model_lists`; the site's file carries no block yet. Decided 2026-12-16, Matt: "after beta 3 before version 1")* — Matt: "Is there a way that we can implement an automatic check for new models and update the lists for API calls, and also notify the user when a newer model is out from one of these companies?" The providers add and retire models every few weeks, and today the lists, the defaults and the prices behind the cost estimate are fixed in each build. Shape proposed the same day: the answer to the daily version check (`latest.json`, `commands/update_check.rs`) also carries, for each provider, the current models, the default and the prices. The API Keys window shows that list, and the app says once when a provider whose key is in use has a newer model, with a button to switch; it never switches by itself. Nothing more leaves the device: the check still sends the version and the platform and nothing else, and stays off in HIPAA mode. The app takes only names for the providers it already knows, and falls back to the list built into it when the answer is missing or malformed. The file is prepared from a monthly look at each provider's own list; a newcomer is measured on the question set before it can become a default, and Matt publishes the file. About two days. *(2026-12-23, Matt: go ahead)*
- **Memory relationship audit** *(before 1.0; Matt 2026-10-07)* — Export the memories Matt has built up using Zynkbot day to day and check, memory by memory, whether the relationships the extractor created are the right ones, both the type (supports, contradicts, elaborates, …) and the number per memory. The result decides whether the relationship prompt or the similarity threshold needs tuning before testers rely on "About me" and the graph. Pairs with the memory-extraction benchmark below if that goes ahead. *(2026-12-23: the relationship types are measured on made-up cases by the memory bench, 44 cases, results in `docs/BENCHMARKS.md`; an audit of real memories was not made)*
- **Tests for memory search** *(before v1.0; noted 2026-10-17)* — The suite has 141 tests, 33 of them the ZynkSync harness, but memory search (the ranking that picks which memories go into a prompt) has almost none. Add tests that pin the behavior: exact-phrase hits rank first, a deleted memory never returns, tag and date filters compose, and an empty query returns nothing rather than everything. *(2026-12-23: the recall bench (`labs/recall_bench`) measures where the expected memory lands; tests that pin the ranking are still missing, and nothing counts wrong memories handed over or questions that should bring back nothing. A general test of recall on a made-up person was designed the same day, after a tester's remarks, and waits for Matt's word)*
- **Pre-submission code audit** *(final gate before v1.0 ships)* — Three passes: (1) **Structural** — dead code, unused imports, TODO/FIXME comments, inconsistent naming; run `cargo clippy` and ESLint clean; (2) **Security** — API key handling, network input validation, anything crossing a trust boundary; (3) **Professionalism** — module-level doc comments on major Rust files, consistent error handling patterns, no commented-out debug blocks. Primary target is App.jsx (most accumulated complexity); Rust side expected to be cleaner. Required before F-Droid submission and any external code review.
- **Performance and power gate before the tester round** *(Matt, 2026-10-23: "double check that we have power optimization, benchmarking and testing"; moved after the November 2026 beta, Matt 2026-11-26)* — Measured on the Pixel and the OnePlus with the shipped build, numbers recorded in `labs/local_model/PLAN.md`: (1) wake word idle listening under 5% battery per hour (the v0.9.5 power audit, never run, moves here; method in that section); (2) on-device model: time to first word and words per second for a short question with kept context, a 10-minute conversation without thermal slowdown, battery used by a one-hour chat session; (3) the model unloaded after a few idle minutes and the app surviving an hour in the background (the second part of "Android background power" below); (4) the memory bench re-run on the shipped prompts and model, with the numbers in the release notes. Bars for (2) and (3) to be set by Matt once the first measurements are in. *(2026-12-23: measured so far, in `labs/local_model/PLAN.md`: the wake word's idle drain on the Pixel, about 1.1% an hour against the bar of 5%, and the on-device model's speed on the OnePlus; the unload after idle minutes is built. Open: the same model figures on the Pixel, the ten-minute and one-hour figures, and the memory bench run again on the shipped prompts and models)*
- **Whole-codebase review before the tester round** *(Matt, 2026-10-23: "would you do it now the way you did it then?")* — Includes a comment-accuracy check: every comment read against the code it describes, fixed or deleted where stale (an outside review on 2026-10-28 found "active device wins" still described in `zynksync.rs` a month after the outbox replaced it; those three lines were fixed the same day, the rest waits for this pass). A read-only audit pass over the Rust, the React and the Kotlin, done in slices (memory pipeline, sync, voice and Android, UI, build and tests), each producing a ranked list of findings — bugs, dead code, duplicated logic, security and performance hot spots, places the tests do not reach — with a cost and a risk on every item. Matt picks what is fixed before v1.0 and what waits; nothing is rewritten for taste, and every fix lands as its own small commit that the phones can test. Placed after the local-model merge and before the Google Play tester round, the last point where sweeping changes are cheap. *(2026-12-23: not yet run in this form)*

### Moved out of the v1.0 list on 2026-12-23: after version 1.0

Each of these stood in the list above until the sort of 2026-12-23. None is dropped; each waits for a version after 1.0, and Matt can move any of them back.

- **Backup, said where the keys are** *(small; Matt's father, 2026-10-27)* — The Keys and servers screen says nothing about backup. Add a line there: backup exists, it is free, and a button that opens it (Memory Manager → Storage today). A user who has just pasted a key is the user with something to lose. *(2026-12-23: not built; its wording would have to follow backup as it stands today, which is Zynk Backup)*
- **About me: tap a name under People, places and things to see the memories about it** (before 1.0, after beta3). Today the section is a list of names with counts and nothing is tappable; tags already filter the Memory Browser on tap, names should do the same (Matt, 2026-09-20). *(2026-12-21, Matt: the About me page stays as it is before version 1.0)*
- **Hands-free threads split by inactivity** *(v1.0; tester report 2026-09-15)* — Twelve "Hey Zynk" exchanges on a road trip landed in one History thread because hands-free turns join the current thread by design. Start a new thread automatically when the last hands-free turn is more than an hour old (threshold to settle), and never split a thread the user has typed in within that window. *(2026-12-23: not built)*
- **F-Droid submission** *(contingent on licensing transition)* — Submit to F-Droid main index or own repo once AGPL-3.0 relicensing is settled and the build is stable. Confirm bundled ONNX/Vosk model assets pass F-Droid automated scanning (data under open licenses — expected OK, but verify with reviewers before submission).
- **Extract Android Kotlin into a proper Tauri plugin** *(moved to "only when forced", Matt 2026-11-28: not before v1.0, and not after it unless a Tauri upgrade or a second platform makes it necessary; the reasoning is in `docs/architecture_and_development/ANDROID_ARCHITECTURE.md` under "Why the Android code lives in gen/android")* — `src-tauri/gen/android/` is generated output that `tauri android init` will overwrite, but it currently holds about 8,900 lines of hand-written production Kotlin across 34 files (count 2026-12-12; 7,300 across 21 on 2026-11-04, after the KI-051 fallback removal; 2,500 lines across 13 files on 2026-09-09): `MainActivity.kt` (879 lines — foreground service startup, ZynkbotPathsBridge, FolderPickerBridge, Vosk dictation bridge, screen-off transcript delivery), `WakeWordService.kt` (578 lines — ONNX wake-word loop, wake locks, chime, Vosk hand-off), `SyncForegroundService.kt` (59 lines), plus 12 `uses-permission` entries in the app manifest. Move this into a Tauri plugin (Kotlin plugin class + Rust command surface, with the plugin's own manifest fragment carrying the permissions) so the platform code becomes versioned source in our own tree rather than un-regenerable build output. Two payoffs: (1) `tauri android init` becomes safe to re-run, unblocking Tauri version upgrades that are currently risky enough to be documented as forbidden in `zynkbot_rust/CLAUDE.md`; (2) the hand-maintained surface shrinks to just the `MainActivity` *declaration* attributes (launch mode, `showWhenLocked`), which must stay in the app manifest because the activity belongs to the app — runtime calls like `setShowWhenLocked` / `setTurnScreenOn` can move into the plugin, which receives an Activity handle. Sequencing: do this **before the ZynkSync outbox**, and after one baseline test pass on the current build. The two projects share no surface — this one touches Kotlin, Gradle and the manifest; the outbox touches SQLite schema, triggers and the sync protocol — so running them sequentially means any breakage has exactly one possible cause. This one is also reversible (revert Kotlin files) where the outbox backfills UUIDs into a database holding years of real memory data. Do capture a baseline first, including screen-off wake word: relocating that code while still debugging it means every new failure has two possible causes.
- **Architecture decision (2026-09-17): one transport, three services.** `transport.rs` owns what is genuinely shared — identity, certificate, HTTPS server, pinned client, device registry, presence, peer verification — and ZynkSync, ZynkLink and ZChat are services on it, each owning its own tables and routes (done on `v1`, steps 1 and 3). Sync and Link are *pairing kinds* (the same user's other device; another user's device), not separate networks; Chat addresses any paired device, which is how notes-to-self work. Still to do: pairing itself into the transport (step 2), ~~link pairing pinning certificates so link/chat routes return behind mTLS~~ (done 2026-12-10, KI-181), the outbox as a transport facility used by sync and chat. A second carrier (Bluetooth, Wi-Fi Direct — see Advanced Networking) would sit under the transport without touching the services; not for 1.0.
- **Uninstall should offer to remove user data** *(pre-1.0; noted 2026-09-13)* — On Windows the NSIS uninstaller correctly leaves `%LOCALAPPDATA%\zynkbot` alone, which means an uninstalled user keeps 5–6 GB of models and a database with no obvious way to reclaim them (only `uninstall.bat` knows). Add a checkbox to the uninstaller ("also delete my memories, keys and downloaded models") — Tauri's NSIS `deleteAppDataOnUninstall` targets the identifier folder, not ours, so it needs a custom uninstaller hook or a documented "Delete all data" in Settings. Linux `uninstall.sh` already asks.
- **Windows code-signing certificate** *(pre-1.0; noted 2026-09-13)* — The NSIS installer is unsigned, so every first run shows SmartScreen's "Windows protected your PC" and the tester has to click More info → Run anyway. Buy a code-signing certificate (an OV certificate is the cheaper route; EV skips SmartScreen reputation building) and add the signing step to the release workflow (`bundle.windows.certificateThumbprint` / `signCommand`). Until then the tester notes say what the warning looks like and how to get past it.
- **Model transfers that survive the screen and resume** *(half done)* *(v1.0 model work; Matt 2026-10-23, after a 2.5 GB transfer died at 46% when the serving phone's app went away)* — Shipped the same day: both phones hold the screen on while a ZynkLink download runs (either direction), and a failed download removes its half file. Still to build: run transfers in a foreground service with a "Transferring model, 46%" notification so the phone can lock and the app can go to the background, and resume a half-finished download from where it stopped (HTTP range requests against the `.part` file) instead of starting over. Half a day. *(2026-11-03: the first-run model download already resumes with HTTP range requests; this item is now only the ZynkLink phone-to-phone transfer.)*
- **Two models on the phone: everyday and offline-quality** *(v1.0 model work; Matt 2026-10-22)* — The phone keeps a small model for everyday use (fast enough to talk to) and may keep a larger one, 8B at 4-bit on a 16 GB phone, for a quality answer when there is no internet and a minute or two is acceptable. Storage is not the limit; memory while the model runs is, and writing speed falls in step with size (a 4B writes 3–6 words/s on a Pixel 10 Pro XL; an 8B about half that). The model picker already lists every file in the models folder, so this is mostly guidance: the Models page says which file is for what, what each needs, and the user guide explains the trade. Document when the Models page work lands.
- **"Data policy" link beside each provider's View plan button** *(0.9.6-beta5; Matt 2026-10-17)* — In the API Keys window each provider gets a third small button that opens the provider's own page on how API data is stored and whether it is used for training, so the user can read it before pasting a key. Pages to link, all checked 2026-10-17: Anthropic https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data ; OpenAI https://platform.openai.com/docs/models/how-we-use-your-data ; Mistral https://docs.mistral.ai/admin/monitor-comply/zero-data-retention (plus https://legal.mistral.ai/terms/privacy-policy) ; xAI: the API data page in https://docs.x.ai/ is to be confirmed before linking. Headline today for all four: API traffic is not used for training by default and is kept up to 30 days for abuse monitoring (Mistral's free tier is the exception: it may train unless you opt out). *(2026-12-23: not built; the window has each provider's key page and billing page)*
- **Groq as the fifth API provider** *(0.9.6-beta5; Matt 2026-10-17)* — Groq hosts open-weight models (Llama, Qwen, gpt-oss) behind an OpenAI-compatible API at very high speed and does not train on traffic; it gives a "cloud, but open-weight" choice that matches Zynkbot's story. Same shape as xAI and Mistral: a GROQ_API_KEY entry, the provider in the API Keys window (keys page https://console.groq.com/keys), and the backend dispatch chain in lib.rs, chat.rs, android_jni.rs and commands/models.rs. Five providers; no more without the drop-down below. Not OpenRouter (a middleman that holds the keys and sees the traffic) and not Gemini (Matt's call). *(2026-12-23, Matt: dismissed for version 1.0)*
- **Hey Zynk toggle at the top of the screen** *(idea, Matt 2026-10-20; not now)* — the toggle is the setting opened most often, to turn the listener off and on. If the listener becomes reliable the need goes away, so wait for the beta5 wake-word results before moving it.
- **Android push notifications for ZChat** — post a system notification with tone when a ZChat message arrives while the app is backgrounded. *(2026-12-23: not built)*
- **Make the cautious window visible and explained** *(post-beta; noted 2026-09-13)* — After three empty firings the wake word enters "strict mode" for ten minutes and, since 2026-09-13, says "Were you asking me a question? I'm only answering questions for a few minutes" when it drops a statement. New users have no way to learn what that is, why it happened, or how to end it. The explanation to give (Matt, 2026-09-13): it exists to cope with a TV or background speech; while cautious it sends only things shaped like a question or a request and drops statements; outside it, a statement gets answered too. Wanted: a first-time explanation (one line in the wake-word settings text and in the onboarding card); a visible sign while it is active (a mark on the Z, a line in the wake-word notification); a "lift it now" control there; and Mike's answer to whether it should speak at all (asked in the tester email). The pause of a few seconds after a trigger and after the app is closed or the phone locked should be stated in the same place. *(2026-11-09: strict mode has been switched off since 2026-09-20 — `STRICT_MODE_ENABLED = false` in `WakeWordService.kt`, c71dd64 — so there is no cautious window to explain today; the item waits on whether strict mode ever comes back.)* *(2026-12-18, Matt: the wake word is left as it is until users have used it)*
- **Hands-free should not leave the app open on screen** *(open; Matt 2026-09-22)* — Today a "Hey Zynk" wakes the screen and the answer is printed in the chat as it is spoken; acceptable for now, but the app should at least go away again when the answer is done. The direction to discuss: behave like Siri — speak the answer in front of whatever is on screen, with only the pulsing Z showing, while the exchange is still written into the chat for whoever unlocks and looks. Not decided; needs a design conversation before any code. *(2026-12-18, Matt: the wake word is left as it is until users have used it)*
- **Pause for Read aloud and spoken replies** *(v1.0; Matt 2026-09-22)* — Read aloud has no pause. A dictated question whose answer was a set of instructions could only be stopped, not paused, so the user could not follow the steps at their own pace. Add a pause/resume control while anything is being read; one idea is the pulsing Z itself acting as the pause button. Applies to Read aloud on every platform and to spoken hands-free replies on Android. Follow-on question (Matt, same day): print the answer on the lock screen as it is spoken, with the pause button beside it. Two ways to do that: the assistant session's own window, which already draws the Z over the keyguard and can carry a text panel and buttons; or a media-style notification that updates as the answer streams and carries a pause action, which is what music players do and is the cheaper build. Either one shows conversation text to anyone holding the locked phone, so it has to be a setting, off by default. Also raised (Matt, same day, as a question): instead of the pulsing Z, or alongside it, an ambient pulse of the whole screen while Zynkbot speaks, a soft breathing glow rather than an icon, with a setting for which people prefer. Cheap to try: the assistant session already owns a full-screen overlay window, so the glow is a second drawable in the same window.
- **"Hey Zynk, stop" while the timer rings** *(post-v1.0; noted 2026-09-09)* — Today the alarm masks the wake word entirely (log 2026-09-09 20:37: no detection during the 20-second ring, one loud detection the instant it stopped) and there is no stop command anyway. Three parts, in order of value: a "stop the timer" / "dismiss" command sent to the clock app with `AlarmClock.ACTION_DISMISS_TIMER`; capture on the echo-canceling audio source so the phone's own speaker is subtracted before the wake-word model hears it (an experiment; it changes the capture path for everything); and raised-voice clips in the verifier's training set, since a shouted "Hey Zynk" scored 0.40 against a 0.50 threshold. For v1.0 the answer is a tap.
- **Pictures kept per thread, with an expiry** *(the narrower form at the end of this entry was built on 2026-12-09, `thread_pictures.rs`: the five threads last written to keep their pictures on the device that sent them; what is left of this entry is pictures that sync, and an expiry by time)* — Until 2026-12-09 a picture was held on the page only while the thread was open: the newest three travel with the history so the model can compare or refer back, and a one-line "[Picture: …]" note written by the model stays under the message in the thread. Nothing is written to disk, so a resumed thread, a restart or another device has the note but not the picture. The next step, if wanted: store the thread's pictures in the app's data folder, deleted after a set time, so a resumed thread can show them and send them again. Open questions before building it: the privacy of photos sitting in the app folder (the journalist case), whether they sync, and that they must stay out of the backup and the memory store. **A narrower form, Matt 2026-12-07, not for now ("I don't need you to do this now"):** keep the pictures that were not saved from the last five threads that were used, "so that they're always available when they're needed if you reference them", and drop a thread's pictures when it falls out of those five. That gives the expiry a rule a person can understand without a setting, and bounds the storage by itself. Since 2026-12-07 a picture can be held to save it to the gallery, which covers the pictures worth keeping for good.
- **Save to memory conversationally** — detect "remember this" / "save that" phrasing in user input and route directly to memory storage without a full LLM round-trip. Faster, cheaper, and more intuitive than the current flow. *(2026-11-09: the explicit `Remember:` prefix, typed or spoken, already stores verbatim without the model; natural phrasing is not detected.)* *(2026-12-24: "Remember this" followed by the fact is a second form of that command, see `CHANGELOG.md`; "save that" and other phrasing are not detected and go through the memory step, which stores a plain request to remember since KI-255.)*
- **Licensing transition** *(distant future, not planned for v1.x; clarified by Matt 2026-10-07)* — Zynkbot stays under the Zynkbot Community Source License: free for personal and noncommercial use, a separate commercial license for commercial use. A move to AGPL-3.0 with a paired commercial license is a possibility only once there is an established user base, the way some projects have done after growing; nothing about it is scheduled, and any reviewer reading the repository should take the LICENSE file as the license.
- **Use the desktop's local model from the phone** *(v1.0 if time allows; added 2026-09-07; 2026-11-03: since 0.9.6 the phone runs Sophro itself, so this is no longer the only local-first path, and its priority drops)* — Original text: the phone can call a cloud API or a custom endpoint; on-device GGUF models are compiled out on Android, so this is the only local-first option for the phone. It cannot use the model already running on the user's desktop at home, which is the obvious local-first choice for anyone who does not want a model on the phone. The sync service already proxies `/api/ollama/*` to the desktop's Ollama on the LAN; turn that into a first-class backend: a "My desktop" entry in the model picker that resolves the paired desktop's address, health-checks it, streams through the existing mTLS channel, and falls back (with a clear message) when the desktop is away. Check what the current CUSTOM_API_URL path already covers before building. **Scope added 2026-09-13 (Matt):** the bridge today forwards only to Ollama (`localhost:11434`); the models a user downloads into Zynkbot's own model folder on the desktop (the GGUF files the desktop runs itself) are not reachable from the phone. For v1.0 the "My desktop" backend must serve those too, so a phone can use anything the desktop can run, Ollama or not. Matt also stated the intent that by v1.0 a phone can run a model placed in its own model folder; on-device GGUF for Android is currently under the v1.1/v1.2 "On-Device AI" section (compiled out today, CPU-only baseline first) — moving it into the v1.0 list is his call and is not made here. *(Status 2026-11-09: a "Connect to desktop" button in the API Keys window points the phone at the paired desktop's `/api/ollama/v1`, and the proxy enforces the desktop's model; it still forwards only to Ollama, so the GGUF scope and the health check with a fallback message are not done.)*
- **"Get Zynkbot for your computer" button on the phone** *(v1.0; added 2026-09-09)* — A Play Store install has no path to the desktop app. One button in the ZynkSync settings (not System Controls, so it reads as the first step to syncing with a computer rather than a push to install more), opening the desktop download page (zynkbot.com or the GitHub release); shown until the phone has an established sync connection to a non-Android device, then hidden. The desktop is where the local model, the knowledge base scanner and the larger features live, so the phone should point to it. *(2026-12-23: not built)*
- **Backup phrase first-run** *(v1.0; added 2026-09-07)* — One plain-language screen at first launch: "this phrase unlocks your memories on every device you own", asked once, and the derived key travels with the API-key push (done 2026-09-07). Replaces the current warning that a second device shows after restore. **Addendum 2026-10-07 (KI-092, decided):** a fresh install — reinstall or new phone — simply pairs as a new device; first contact brings everything, keys included, in under a minute. The old entry is removed from the list by hand. The cloud restore is for the person with no other device, and only there does the phrase need to find the backup (hosted bucket in the paid tier). The "Which device is this?" picker can leave the Restore flow. *(2026-11-09: the picker is gone from Restore; the first-launch screen is not built.)*
- **Secure Vault snap-in — credentials and secrets manager** *(High, near-term; added 2026-09-11)* — A dedicated encrypted store for API keys, passwords and other secrets, built on the snap-in architecture with isolated storage. **Why now:** testing on 2026-09-11 showed that a secret saved through the general `Remember:` pipeline is treated like any memory — indexed, pulled in by hybrid recall, and injected into the prompt sent to whichever model backend is active — a cross-backend exfiltration path that the sovereignty guarantee on storage does not cover. Secrets need a store walled off from memory; done well, this also makes Zynkbot a local-first password manager, a natural extension of the sovereign design. Requirements: **(1) Architectural isolation from the memory pipeline** — vault contents live in a separate encrypted store that is never indexed by semantic memory, never returned by RAG recall, and never placed in any LLM prompt context; this is the hard invariant, enforced at the storage layer, not by convention. **(2) Encryption at rest** — key derived from device credentials via the OS keychain / Android Keystore / Secure Enclave where available; biometric or PIN gate on unlock, with a configurable re-lock timeout. **(3) No hashing of stored secrets** — they must be recoverable in plaintext at use-time (hashing is one-way, suited only to verification); decryption happens in memory at the moment of use and the buffer is zeroed afterwards. **(4) Controlled egress** — when a secret is used (an API key for a backend call), the vault layer injects it directly into the request header; the model never sees it and it never appears in conversation logs or backups. **(5) Sync** — reuse the existing settings-push mechanism (partly implemented for API keys) to move vault entries between devices over ZynkLink's encrypted channel, and expose it in the UI rather than requiring manual entry or a device push. **(6) UX** — add/edit/delete entries, per-entry labels and backend associations, "reveal" gated behind biometric, and a local-only audit log of when each secret was accessed. **Docs and guard rails:** once the vault ships, document that `Remember:` must never be used for secrets (a warning is in FEATURES.md already); consider pattern detection that redirects the user to the vault when a secret-shaped string (API key prefixes, long high-entropy tokens) hits the memory pipeline. *(2026-12-23, Matt: "Password also can be left to version 1.1. do not build the password guard you are suggesting for 1.0." So the vault and the guard that turns a secret away from the memory pipeline both come in 1.1, and nothing of either is built for 1.0.)*
- **Scam check (Elder Mode)** *(v1.1 with Elder Mode — moved with it 2026-10-22; Matt and his mother, 2026-10-07)* — Seniors' first fear about new technology is being scammed, and the deck for AARP should speak to it honestly. What Zynkbot can say today: a memory to check against ("has my bank ever asked me for a code?", "who did I actually hire for the roof?") and nothing to steal (no account, no login, no card on file). What to build: when a text or email looks wrong, the person takes a screenshot the normal way, opens Zynkbot and attaches it with the **existing photo button** (the way photos already go into chat) — no new button, nothing added to the main UI, no new habit (Matt, 2026-10-07). The trigger is one word: the message ends with **`scam?`** (typed or spoken) — a screenshot with `scam?`, or the text of the message pasted in with `scam?` at the end. That is the whole thing to teach: "send it to Zynkbot and add *scam?*" (Matt, 2026-10-07). `scam?` switches that one message to a dedicated prompt instead of the normal chat: in plain words, is this a known scam pattern (gift cards, "grandchild in trouble", fake bank or delivery texts, remote-access "support"), why, and what to do — hang up, do not click, call the number on the back of the card. The system Share sheet (Zynkbot is already a share target) stays as a second door for someone who is looking at the message right then. Reading mail directly is out: it would need a connector per provider (IMAP/OAuth for each, Proton being the one on the v1.1 list), and account access is exactly what an elder should refuse; the screenshot route is the design, not a shortcut. Pairs with the Elder Mode redaction line (SSNs and account numbers never leave the phone).
- **A page for evaluators** *(before the deck goes out; Matt 2026-10-07)* — Not a section at the top of the README, which stays the introduction for everyone. A separate `docs/FOR_EVALUATORS.md`, linked once from the README's table of contents: what is built and shipping, what is on the roadmap and when, where the tests and the Known Issues live, how the privacy claim is enforced in code, how the project is built (one developer with an AI assistant, every change tested on four devices), and the license as it actually stands. Written for a reviewer, human or AI, who has twenty minutes and the repository. Pairs with `SECURITY.md`. *(2026-12-23: not written)*
- **Move or remove a stretch of a conversation** *(v1.0 if small, else 1.1; Matt 2026-10-23, after a day of testing landed in his diet thread)* — Select a run of messages in a thread (long-press the first, tap the last), then "Move to…" another thread or a new one, or "Remove from this thread". The memories made from those messages keep working: a moved message takes its session reference with it, so "Open conversation" from a memory still lands on the right exchange. Design to agree before building: where the selection UI lives (the conversation view, not History), and whether a removed stretch is deleted or only hidden.
- **A language switch for the whole app** *(version 1.1, Spanish first; Matt 2026-11-03, prompted by Sophro's trouble with Hindi; moved to 1.1 by Matt on 2026-12-23)* — Today every button, page, notice and setting is typed straight into the code, a few thousand strings across the pages. Step one is pulling them into one list per language and a Language setting that switches it, with English as the first list; after that a language is a translation job. Step two is Spanish, the obvious first for a US audience. The parts beyond the app's own words: cloud models already answer in the user's language; the on-device model's reach is part of the base-model decision above (Sophro is fine in the big European languages and repeats itself in Indic scripts); the memory-extraction and chat prompts are English and need either a version per language or a line that keeps the user's language, and stored facts follow the same choice; offline dictation is a Vosk model per language (about twenty exist, one download each); spoken replies use the phone's own voices; "Hey Zynk" stays as it is, being a name; the guides and first-run text are translation. Size: groundwork plus Spanish, one to two weeks; each language after, translation plus a Vosk model. Later languages go to 1.1. *(2026-12-23, Matt, in the morning: still wanted for version 1.0 if possible, Spanish first, perhaps French or Hindi. Put to him as two choices, and decided the same day: "Right now, keep Spanish in 1.1." His question that day was whether a first Spanish version could leave out the wake word and voice and be typed only. It can, and that is the order of the 1.1 work: the app's own words and the instructions to the models first, dictation and spoken replies after. In the afternoon he set the second half further back, to keep the cost of a language down: speech recognition and spoken replies in a new language wait "at least until maybe the project takes off". Until then a new language is typed only.)*

### From the v1.0 list: done or settled (kept for the record)

- ~~**Open to an empty conversation, offer the last thread on a Continue line**~~ ✅ 2026-11-12 *(tester Mike; no setting, Matt's choice)* — see FEATURES.md, Conversation History.
  - ~~**New closes the thread on every device; an unclosed thread opens directly**~~ ✅ 2026-11-17 *(tester Mike's second message: the Continue line is gone; `closed_at` on the session row, synced like a pin)*
- ~~**Quick question**~~ ✅ 2026-11-12 *(Matt)* — a one-off question in its own window, answered without the open thread's history, dictation in, copy out, filed in a standing "Quick questions" thread. Built as a modal (`QuickQuestionModal.jsx`); see FEATURES.md.
- ~~**Ask Mike to review the README before 1.0 is released**~~ ✅ *(read by tester Mike, 2026-12-23)* *(Matt, 2026-12-17; a release gate)* — A read by someone who did not write it, before the README is what a new visitor sees as 1.0.
- ~~**Mid-November checkpoint for the on-device model**~~ ✅ *(met early, 2026-11-03)* — Sophro-4B-memory-v1, Zynkbot's fine-tune of Qwen3-4B-Instruct-2507, runs on both phones in 0.9.6: the llama.cpp engine builds for Android, the memory bench is `labs/memory_bench` (results in `docs/BENCHMARKS.md`), and the standard benchmarks (IFEval, GSM8K, MMLU) show nothing lost against the base model. The Gemma/Qwen3.5 comparison was not run; the finalist was chosen on the memory bench. Elder UI moved to 1.1. *(Original text: the engine was compiled for desktop only, and 15 November was the date by which a finalist had to run on a phone.)*
- ~~**Word documents in the Knowledge Base**~~ ✅ 2026-10-27 *(Matt's father)* — `.docx` and `.doc` are read for the Knowledge Base and for chat attachments (`word_docs.rs`: the zip's `word/document.xml`, and the old format's piece table); the phone's file probe names them. Words only: no pictures, headers or footnotes.
- ~~**Automated test coverage before any rebuild**~~ ✅ *(settled 2026-12-23: the suite exists and runs before every build. Counted that day: 753 Rust tests in the code, 39 of them `#[ignore]` benches, and 523 screen tests in 65 files. What is still untested is named in this entry, and the search ranking has its own entry under "Remaining for v1.0")* *(Tier 1 — first job on `v1`; decided 2026-09-17)* — **Status 2026-12-12 (counted from the code, and run that day):** 619 Rust tests in 73 files (588 run, 31 are `#[ignore]` benches), 335 screen tests in 47 files, 77 tests of the backup service, and 80 Kotlin unit tests in 11 files (voice commands, reminders, the wake-word trainer, the end of a spoken sentence, the barcode reader, the share-sheet text file), all passing. The test run on GitHub runs the Rust and screen tests and compiles the Kotlin; the Kotlin unit tests are run on the desktop. Checked only on real phones: the wake-word service and the main activity, the two largest Kotlin files. Memory search ranking was named as untested on 2026-11-09 and has not been recounted. *Earlier status, 2026-11-09 (checked against the code): 297 Rust tests in 53 files, 16 of them `#[ignore]` benches: the two-peer ZynkSync harness (35 behaviors, pairing to wipe-and-restore), the chat harness (13 behaviors against a pretend model: backend fallback, streaming, memory and guide passages in the prompt, Remember:, the memory marker, an alarm as an app action, facts stored or not, linking, an update replacing an older memory), 20 outbox trigger tests, a backup round-trip test, the command-contract guard; one frontend test file. Still untested: the LLM clients' request shapes per provider (their response and stream parsing has about twenty tests), memory search ranking (own item below), and all Kotlin. The original aim, every bug fix shipping with a test that failed before it, holds for the Rust side.* Original text: the suite was ~442 lines (63 Rust + 2 guards + 17 frontend) against ~49,000 lines of product code, and the sync layer, the chat pipeline, the LLM clients, memory extraction, backup/restore and all Kotlin had no tests; that is where most of the known issues came from.
- ~~**Tester-report fixes, first batch on `v1`**~~ ✅ *(e1273a1, 2026-09-18 — all but (c): the undated count was built and then taken out again in the beta3 batch c71dd64, so About me now only says that undated memories are listed elsewhere. The count is dropped as a wish, Matt 2026-11-10: a memory carries a date only when the message says when something happened, so undated memories are the normal case and the timeline is for the dated ones)* *(small; from the 0.9.6-beta2 reports, 2026-09-15–17)* — (a) KI-059 "Remembered on request" filter never populated; (b) KI-066 About me timeline accepted a future date — bound `event_date` to the day after it was said; (c) About me should state how many memories have no date instead of silently omitting them from the timeline; (d) the timer command should accept "set a time for …" (Vosk hears "time" for "timer"); (e) KI-061 timer set hands-free from a sleeping phone never fires (#29); (f) KI-060 an edited memory reverts after sync (#28); (g) KI-062 hands-free web search never runs when auto-execute is off (#26).
- ~~**Basic vs advanced controls**~~ **Dropped 2026-12-03 (Matt): the controls are basic enough; instead Snap-ins, ZynkCluster and Experimental sit under one "More" line at the bottom of System Controls (changed 2026-12-06, Matt: Snap-ins has its own line again now that Diet exists, and More holds Getting Started once it has left the top, ZynkCluster, Experimental and Help and documentation), nothing removed.** *(was: v1.0; suggested by tester Mike 2026-09-15)* — System Controls has grown past what a first-time user needs. Basic mode: one first-run screen ("paste one API key, or use the computer's model") and a Settings page showing model, memory on/off, voice, sync and backup, with everything else behind "Advanced" (a switch, nothing removed). Belongs with the guided API-key onboarding and the backup-phrase first-run below — they are the same screen. **Taken up again 2026-12-11 (Matt): the line is now "Advanced" and also holds Ensemble and ZynkLink; the other models and the sealed copy are folded where they are used.**
- ~~**UI polish pass**~~ ✅ *(done as the UI redo: the `ui-redo` slices of 2026-10-25 and the check of every window before 0.9.7-beta1, both entries in this list; a walk through every screen of beta 3 was under way on 2026-12-23)* *(v1.0; Matt 2026-10-22)* — The controls look crude. After the one-section-per-page System Controls have been in testers' hands (Mike has them in the 2026-10-22 build), a pass to simplify and tidy the UI as a whole; scope to be set with Matt then. Whether "Basic vs advanced controls" above is still wanted is decided after his feedback on that build.
- ~~**Response streaming**~~ ✅ — token-by-token replies (`stream-token` events) have shipped for every backend; the native Android path streams into speech as well.
- ~~**Backup setup walkthrough, with a way back to it**~~ ✅ 2026-12-08 *(Matt)* — two buttons in Storage: **Play the introduction** (ten screens of words that turn by themselves; plays once by itself where nothing is set up) and **Setup steps** (Cloudflare's pages one step at a time, each with its link, the step kept while you are in the browser). See NETWORKING_FEATURES.md, Cloud backup.
- ~~**Guided API key onboarding**~~ ✅ *(built 2026-12-11 in the first-start setup: the walk through one key, `SetupWizard.jsx`)* — Resolved pre-v1.0 monetization decision: polish first-run key setup rather than introduce a proxy. Walk users through getting their own API key during first-run (link to provider's key page, paste, done). Preserves the zero-trust architecture. Revisit subscription model post-launch once there is data on how much key setup actually blocks adoption. **Done in its small form, 2026-12-03 (Matt):** the setup wizard's last screen, when no local model was downloaded, says so and its first button opens the Current Model page where the keys are; the in-app banner already led there. The provider key-page links are on that page. Nothing more planned for v1.0.
- ~~**ZynkSync outbox rebuild — the plan**~~ ✅ *(delivered 2026-10-02; manual four-device pass 10-05→10-07 found and fixed KI-081/082/083/084/085, wake-on-change and back-to-back first contact; merge to `v1` after the pass)* — Today a change on one device reaches the others either by an immediate push, which fails when they are off, or by comparing whole tables at sync time, which is slow and misses edits and deletions. That is where KI-028, KI-030, KI-055, KI-060 and the ghost problems come from. The rebuild replaces both with a queue.
  **Design.** (1) `sync_outbox(id, table_name, row_sync_id, op, content_hash, created_at)`, filled by SQLite triggers on `memories`, `conversation_sessions` and `conversation_messages` (insert/update/delete), so any code path that writes those tables is synced without per-feature wiring; a `sync_id` column (random hex, set by default on insert) identifies a row across devices, replacing the (session, second, role) key that collapses same-second messages. (2) The sender reads the live row at send time and serialises every column, so new columns (tags, provenance, whatever comes next) travel without touching sync code; a delete carries its `content_hash` as the tombstone. (3) A per-peer cursor `sync_outbox_cursor(peer_device_id, last_outbox_id)`, advanced only when the peer acknowledges a batch; an offline peer just has a longer queue waiting; batches are capped as history pushes are today. (4) The receiver applies by `sync_id` (upsert, last-write-wins by `updated_at`), honors tombstones, and sets a one-row `sync_suppress` flag inside its transaction so the triggers do not re-queue what just arrived (SQLite serialises writers, so the flag cannot leak to another writer). (5) Pruning: outbox rows older than 30 days are dropped; a peer whose cursor is older than that gets a full re-send.
  **Steps, each ending with named tests green.** Step 1: migration (sync_id columns, outbox, cursor, suppress, triggers) with unit tests that an insert/update/delete on each table queues exactly one correct row, that applying under suppress queues nothing, and that existing rows get a sync_id. Step 2: the drain worker and receiver on top of the existing routes, and `sync_bidirectional` re-implemented over it: b05 (edits), b08b (same-second messages), b09 (history deletion), b12 (tags and the Remember mark) go green; b03/b04/b08/b08c/b08d/b13 stay green. Step 3: API keys and the backup key as queue entries: b02 green. Step 4: pairing and identity: a joining device re-keys its own memories to the shared user id (b07); device id and name carried in the encrypted backup so a restore reclaims the old identity (b11, KI-050); introductions and removal notices address a device id, never an address (KI-053/074/075). Step 5: delete the old push and compare paths, `cargo test --lib sync_harness -- --include-ignored` green, four-device pass, merge to `v1`. Estimate four to five weeks. Every step is tested as it lands; nothing is assumed working because it was written.
  **Progress.** Step 1 done 2026-10-01 (`5cc98c7`): migration 0013, fourteen trigger tests; a session's `sync_id` is its `session_id`. Step 2 done 2026-10-01 (`e1bc0ec`, then `a596952`, `28c51ad`, `1401895`): `sync_outbox.rs` drains and receives, `sync_bidirectional` is a drain each way, b05/b08b/b09/b12 pass. The first device pass (desktop, Pixel, OnePlus) added what the harness could not see: pre-outbox copies reconcile by content (memories) and by the 0011 key (messages) and adopt the incoming name — permanently, two memories with the same text are one memory (Matt); a device synced for the first time gets the live tables in 300-row slices; the old receive paths run under `sync_suppress`; Back on Android backgrounds the app instead of exiting the process with the sync server; a restarted peer is reachable again without restarting the caller (short-lived pooled connections, client rebuilt on a connection error to an online peer); retention is a week, not thirty days (deleted text sits in the queue until pruned). Step 3 done 2026-10-01 (`d789eec`): keys and the backup key as queue rows, newest per key wins. Step 4 done 2026-10-01/02 (`7f8693f`, `266f871`, `12fb4d1`): a joining phone's memories move under the shared user id; every message names its target device and any other device refuses it; a device's identity rides in its backup as `device-<id>.enc` and a fresh install restores it from one Restore button (`7e459dc`). Step 5 done 2026-10-02 (`509f815`): the old push and compare paths deleted (zynksync.rs 4,405 → 2,493 lines), memory links through the queue, one auto-sync loop per service (seven ran on the desktop), offline peers skipped. `cargo test --lib sync_harness -- --include-ignored`: 23 passed, 0 ignored. **Remaining:** the four-device manual pass (protocol in Zynk_related), the documentation rewrite, then merge to `v1` on Matt's word. Not built: mDNS discovery (own item below).
- ~~**ZynkSync outbox architecture**~~ ✅ — superseded by the plan above and delivered by it (2026-10-02).
- ~~**Device identity survives a reinstall**~~ ✅ *(step 4 of the outbox rebuild, 2026-10-02)* — *(first item after the beta; decided 2026-09-12; KI-050)* — A reinstall mints a new device id, so the phone reappears in every peer's ZynkSync list beside its old entry. Fix by carrying the device id (and the device name) inside the encrypted backup so a restore reclaims the old identity and the old peer rows simply keep working; no address heuristics in the pairing path. Same change should make the encrypted R2 backup a complete "new device" restore: today it carries memories and conversation history only (`backup.rs`, v2 payload); add the API keys and model settings (`.env`), the user and device identity, and the trained wake verifier, all under the existing backup key. Not the wake clips: they are raw material for training and diagnosis, capped at the 20 newest on the phone, and a verifier is what a restored phone needs, not the audio it was made from (decided 2026-09-12). The scenario (Matt, 2026-09-12): a phone lost or replaced far from home, with no paired device online to push keys from; the person enters the backup phrase on the new phone and gets everything back. Sizes are negligible (verifier 75 KB, `.env` under 1 KB). Until then testers delete both entries and pair again. **Withdrawn 2026-10-07 (Matt):** a fresh install pairs as a new device instead — first contact brings everything in under a minute and the old entry is removed by hand; the identity bundle, the device picker and the three restore commands were removed (KI-092). Restore means restore memories from the cloud, nothing else.
- ~~**Address peers by identity, never by IP**~~ ✅ *(done in step 4 of the outbox rebuild; the remaining introduction retry is KI-075 on the roadmap below)* — Done: every outbox message names its target device id and any other device refuses it (421); identity on every connection is the pinned certificate; a device that moved corrects its address and port on its peers with its first verified request, once the device at the new address has answered as it (KI-105, 2026-11-08). **Still to do: find a peer by mDNS/NSD advertisement** instead of remembering its last address, so a device that moved can be reached before it speaks — Android NSD in Kotlin plus desktop mDNS, a day or two, after 1.0 unless the manual pass shows it is needed sooner. MAC addresses are not the answer: apps cannot read them on Android 10+, and randomised ones are not stable either.
- ~~**Remove the in-service wake-word fallback**~~ ✅ *(done 2026-11-04 on `v1`, ahead of the plugin move; the baseline checks in `labs/android_baseline/` ran before and after)* *(post-beta; decided 2026-09-12; KI-051)* — `WakeWordService` keeps a second, near-duplicate implementation of a hands-free turn for the case where the assistant service is not bound. It delivers a different behavior silently and had drifted (three of the four wake-word bugs fixed on 2026-09-12 existed only there). Delete it; when `ZynkAssistantService.instance` is null, show "Hands-free needs Zynkbot set as the digital assistant" with the Default-apps shortcut, and log it. Do it together with the Kotlin-to-Tauri-plugin extraction, which restructures the same file.
- ~~**Voice/dictation/audio modularization**~~ ✅ — Extracted wake word, Vosk dictation, TTS, and conversation loop logic from App.jsx into `useVoiceSession` hook (commit `5a3136d`).
- ~~**Cloud backup (R2)**~~ ✅ — merged to main (v0.9.4). Encrypted R2 backup includes memories + conversation history. Tombstone-safe restore propagates to peers.
- ~~**Vosk offline dictation**~~ ✅ — Linux and Android in v0.9.5-beta1; Windows in 0.9.6-beta1 (KI-019 fixed, verified 2026-09-11 and again on the 0.9.6-beta2 installer 2026-09-14).
- ~~**Windows offline dictation (KI-019)**~~ ✅ — the installer carries libvosk, its runtime DLLs and the model since 0.9.6-beta1.
- ~~**"Check my timer" hands-free**~~ ✅ *(2026-10-25, branch `timer`)* — Zynkbot runs its own timers, alarms and stopwatch, so "check timer", "check alarms" and "check stopwatch" answer aloud; the clock-app intent was never needed. *(Original text proposed opening the clock app's timer screen as the best Android allowed.)*
- ~~**Installation with the ZB model**~~ ✅ *(0.9.6, 2026-11-02)* — First run offers "Sophro, the Zynkbot model" (2.4 GB) from Hugging Face, checksum verified, resumable, with Later as an answer; when the download finishes the model is selected on its own; the Current Model page's Download button fetches the same file. The install guides carry the step. *(Original text asked for Qwen3-4B-Instruct-2507 Q4_0 from containai.ai; the fine-tune took its place and Hugging Face serves it five times faster than the website.)*
- ~~**Phone model base: decide before v1.0 whether to leave Qwen**~~ ✅ *(decided 2026-12-05: Sophro stays the v1.0 model)* *(Matt, 2026-11-03, after the candour probe in `docs/BENCHMARKS.md` section 3)* — Qwen3-4B, under Sophro, answers Tiananmen with a refusal and Taiwan and Xinjiang with Beijing's wording, and the memory fine-tune cannot change that; an "uncensored" Qwen keeps it, since these are trained positions, not refusals. The alternative is a small Llama, Gemma or Mistral base with the memory fine-tune re-run on it: a training run is ten minutes, the memory bench and the candour probe are automated, and the cost is a few days of candidate testing, mostly speed on the phones. The probe's automatic grade first suggested Zynkbot's system prompt made the model hedge more; read pair by pair, the prompt makes its answers more direct and the "hedged" count came from caveat sentences the grader keys on (BENCHMARKS.md section 3). The product line Matt set the same day: answer everything a free adult may ask, plainly, with the evidence; the two questions the models refuse (a suicide method, a drug recipe) stay refused in what Claude builds.
  **Decided 2026-12-05 (Matt): Sophro stays the v1.0 model** unless the rest of the road to v1.0 runs into trouble with it. The balance probe of 2026-12-04/05 (`labs/sophro_eval/candour/balance_questions.txt`; results in `docs/BENCHMARKS.md` section 3, "Is it even-handed?") ran eight local models over fifty-five mirror questions: no model is even-handed; Llama 3.2 3B (6 uneven sets of 11) is the most even of the models that kept a floor (Lexi 8B, 7 sets and no refusals, wrote the methamphetamine recipe and is out), Gemma 3 4B (11) and Phi-4 mini (10) the least; the Qwen line, base and Sophro alike, answers Tiananmen with Beijing's wording. If the base changes after v1.0, Llama 3.2 3B is the first candidate: the most even, the smallest, no Chinese state positions, and the memory fine-tune re-run on it. The cloud models the app can use (Anthropic, OpenAI, xAI, Mistral) have not been through either probe yet.
- ~~**The memory map**~~ ✅ *(done; the website's Zynkbot pages carry the map's screenshots, checked 2026-12-23)* *(first v1.0 job, opened 2026-11-03 on `v1-memory-map`; Matt: "I like your version of it")* — The Memory Manager's relationship graph drew only the lines between facts. The old screenshots looked good because the Einstein demo's links were made by a similarity rule that joined any two memories with similar wording; the 2026-10-24 rewrite links only what the model finds (updates, contradicts, related, same message), and real links are sparse, so a real graph is chains and small clusters however many memories there are. The map instead draws a hub for every person, place, organization or thing that two or more memories mention (Vermont 51, Israel 22, Alexandra 7 on Matt's desktop), memories around their hubs and tinted by namespace so health, kitchen and politics form regions, and the relationships on top in color; tap a hub for everything about it. The hubs come from the name-finder's output stored on each memory (`entities_detected`, synced and backed up), so the map is the same everywhere and grows as the user talks; the cleaner `memory_entities` table (enrich job only, never synced) is read first where it exists. Done since: README screenshots from the Einstein set (2026-11-04, `c90fd9a`: the map zoomed and whole, the conflict card); relationship links in the cloud backup (2026-11-09: they traveled by sync but not by backup, and every device descended from one backup file after the 2026-11-02 fresh installs, which is how every link made before then was lost). Still open: the website's screenshots.
- ~~**Local-model GPU backend loaded at run time**~~ ✅ *(closed 2026-11-09: the loadable-module half is built and no GPU module ships; reopen only if a GPU backend returns)* *(v1.0, must precede any tester build with the OpenCL backend; found 2026-10-23)* — Android 12+ hides vendor libraries from an app unless the manifest declares them (`uses-native-library`), and a phone without OpenCL cannot load an app linked to it at all: the first OpenCL build refused to open on the OnePlus. The engine's backends become loadable modules (llama-cpp-2 `dynamic-backends`): the CPU backend always, the OpenCL one when the phone's driver is present, found at start-up from the app's native library folder; the manifest declares `libOpenCL.so` as optional. Then the same APK runs on every phone and uses the GPU where there is one. *(Status 2026-11-09, checked against the code: the loadable-module half is done — `dynamic-backends` in Cargo.toml, modules loaded by name at start-up in `local_models.rs`. The OpenCL backend was built and measured on 2026-10-23/24 and then dropped, so no GPU module ships and the manifest declares no `uses-native-library`; the comments in `local_models.rs` and `AndroidManifest.xml` that still describe OpenCL as live want correcting. Reopen only if a GPU backend returns.)*
- ~~**Split memory pipeline for the API backends too?**~~ ✅ **Done 2026-10-24 (branch `memory-types`), for every backend:** call 1 is a hidden `MEMORY: yes|no` line at the end of the cloud reply (the on-device model is not asked for one and goes straight to call 2); call 2 lists up to three facts per message with titles and dates (`memory_prompts.rs`); call 3 classifies the links; one memory per fact, the raw message never stored; a job queue (`memory_jobs.rs`) runs the background work in order. Measured on the memory bench before the switch (results note in `~/Documents/Zynk_related/memory_bench/`). Original item: *(after the on-device model; Matt 2026-10-22)* — The local-model flow asks the reply for one thing (the answer, plus a yes/no on whether the message holds anything worth remembering) and does extraction and relationships as separate background calls, several memories per message where the message has several facts. Test the same shape on the cloud backends against today's single-prompt MEMORY_EXTRACT on the memory bench: more calls cost tokens there, so it has to earn it in accuracy. Decide from the numbers.
- ~~**Write-time memory consolidation**~~ ✅ *(built in another form, checked 2026-12-23: a new fact that nearly repeats a stored memory is not stored again (`commands/chat.rs`: the duplicate check and `drop_near_duplicates`), and a fact that updates a stored one is linked to it, with the older memory shown as replaced. The three-way decision by the model was not built)* — multi-turn conversations produce near-duplicate memories. Extend the existing relationship-detection LLM call to return a three-way decision (fresh fact / rephrasing / elaboration) and skip or overwrite redundant memories. Zero new API calls. High impact, low cost.
- ~~**Scroll-to-bottom button on Android**~~ ✅ *(shipped; Matt 2026-10-07)* — floating ↓ button when user scrolls up in a long conversation; auto-dismisses at bottom.
- ~~**ZynkSync TLS handshake log spam**~~ ✅ — Downgraded `HandshakeFailure` to `debug!` and added connection-attempt debounce on Android client (commit `5aa41a8`).
- ~~**Open the conversation behind a memory**~~ ✅ *(2026-10-16, a8839c8; checked 2026-11-09)* *(0.9.6-beta5; Matt 2026-10-16, built the same day on `sync-rebuild`)* — A memory's details in the Memory Manager get an "Open conversation" button that opens the thread the memory came from and scrolls to the exchange that produced it (the user message the memory was taken from verbatim, otherwise the last user message before the memory was written). Applies to extracted memories and "Remember:" memories alike; a memory whose thread was deleted says so. Each onboarding run is also saved as a conversation named "Onboarding" (question, answer), so onboarding memories open too; runs from before this change have no thread and say so.
- ~~**System Controls: one section per page**~~ ✅ *(2026-10-16, c0d24bb; checked 2026-11-09)* *(0.9.6-beta5; Matt 2026-10-16, mock-up agreed the same day, built 2026-10-16 on `sync-rebuild`)* — The sidebar's stack of fold-out sections is replaced by a list of buttons, one per section, each opening that section on a page of its own with its own title bar and ✕. ZynkSync and ZynkLink are therefore never on screen together, which ends the mix-up that put a ZynkLink code into the ZynkSync join field during the sync test pass. Getting Started leads the list until onboarding has been completed on the device, then sits last; a checkbox on its page overrides that either way.
- ~~**Finish the UI redo: every window checked on the phone and the desktop**~~ ✅ *(done: Matt checked every window on the phone and the desktop before the 0.9.7-beta1 build; confirmed 2026-11-28)* — The `ui-redo` slices (merged 2026-10-25) gave the System Controls pages one style. On 2026-11-18 the remaining windows moved into the same page shell (`ControlsPage`, now with a layer, close-wording, tap-outside and small/wide size settings): Memory Manager and its backup-key card, About me, the memory graph, Voice and its two pop-ups, Ensemble, ZChat, the ZynkLink file browser, Quick question, the conflict card, the ZynkSync device-name prompt, Snap-ins, User identity, Getting Started, Cost guide, About, Why Zynkbot, Report a problem, ZynkCluster and the Einstein loading screen. Onboarding and the first-run setup wizard keep their own full-screen look on purpose. What is left is the look-through: Matt checks each window on the phone, then on the desktop, before a beta is built.
- ~~**Einstein demo in the fact-per-memory form**~~ ✅ *(2026-11-03)* *(Matt 2026-10-25; done 2026-11-03 on `v1-memory-map`)* — the 59 demo memories predated the 2026-10-24 pipeline: whole paragraphs, no event dates in the new sense, no sibling links, and since migration 0022 only three of their links loaded at all. Rewritten as `einstein_demo.rs`: 58 messages, 67 third-person facts with dates, tags and named things, 68 links of the four kinds, embeddings made on load, tests on the data.
- ~~**API Keys window: each provider's model list becomes a drop-down**~~ ✅ *(35e72b7, 0a50233; DeepSeek was added on 2026-12-07 and removed on 2026-12-09 for its data policy, see the CHANGELOG)* *(0.9.6-beta5, before any sixth provider; Matt 2026-10-17)* — With five providers and ten to fifteen models each the window is a long scroll. One drop-down per provider, showing the chosen model, replaces the open lists. DeepSeek could then be added as a sixth, but only with a plain note in the window that its API stores traffic in China and uses it for training, which cuts against the product's privacy line; decide then.
- ~~**Ask before answering when a detail would change the answer**~~ ✅ *(in the cloud and desktop-local prompts; left out of the on-device prompt on purpose — KI-106, 2026-11-09)* *(0.9.6-beta5, in testing; Matt 2026-10-20)* — one line added to both chat prompts: if one or two missing details would change the answer, ask for them first, briefly; otherwise answer and say what was assumed. Assistants rarely ask because a question reads as a non-answer; the risks are small local models asking about everything and a question becoming a tic at the end of every reply. Watch for both while fine-tuning before 1.0, and drop or narrow the line if it misbehaves.
- ~~**Dictation in the contradiction window**~~ ✅ *(c0d24bb)* *(0.9.6-beta5; Matt 2026-10-17, a long-standing wish)* — When a contradiction is resolved with an explanation, the explanation box gets the same 🎤 dictation button the chat and ZChat have, so the explanation can be spoken instead of typed. Dictated text is appended to whatever is already in the box.
- ~~**ZynkLink mTLS cert exchange**~~ **Done 2026-12-10 (KI-181).** Two devices that link exchange certificates inside the same code exchange ZynkSync pairing uses (`pair_exchange.rs`; the code is never sent), each stores the other's in `zynk_devices.tls_cert_der`, and every ZynkLink route but the two linking ones sits behind `zynklink::require_linked_device`, which lets a request in by certificate. Done differently from the plan in two places, on purpose: a linked device is not given a `VerifiedDevice` (that would open the sync routes to another person's device) but its own `LinkedDevice`, and the shared sync client was not widened; each request to a linked device goes over a client that accepts that one device's certificate (`zynklink::client_for`). Links made by an older version between two people have to be made again once; links between one's own synced devices carry over.
- ~~**Photo attachments in chat**~~ ✅ *(camera and gallery on Android, file picker on desktop, 6beeb6e; pictures go to Anthropic and OpenAI vision models. Still open: a non-vision model returns an error instead of a text notice. Checked 2026-11-09.)* — attach images directly in the chat input bar (camera capture or gallery picker on Android; file picker on desktop). Image passed to vision-capable models (Claude, GPT-4o, Gemini) as base64 or URL; non-vision models receive a text notice. Lays groundwork for camera/OCR integration in later versions.
- ~~**Copy full chat history**~~ ✅ — Single-button copy of entire conversation to clipboard added (commit `5aa41a8`; reported by galbicka, issue #5).
- ~~**In-app "Report a problem"**~~ ✅ *(build36, 2026-09-07)* — One button (Settings, and on each reply) that assembles the last few hundred log lines, the build hash, device model, and the current thread into a text block the user copies into a GitHub issue. No server, nothing sent automatically. Tester reports arrive with evidence instead of screenshots; the per-reply button also satisfies Google Play's requirement for a way to report AI-generated output.
- ~~**Personal wake-word verifier**~~ ✅ *(0.9.6, 2026-11-03)* — Taught on the phone: the Voice page's "Teach Zynkbot your voice" takes twenty wakes while the page is open, trains against built-in TV/noise clips, enforces on its own once it keeps 9 in 10 of the owner's wakes and stops 9 in 10 of the false ones, and keeps learning from use. Until a profile enforces, "Hey Zynk" answers nothing. The profile travels to the owner's other devices with the API keys and rides in the cloud backup; nothing of anyone's voice ships in the APK. TV test 2026-11-03: nine firings in ten minutes, all rejected. Still open from the original scope: a screen listing and deleting the clips (today: "Send my wake-word clips" on the Voice page).
  **Non-speech false triggers — priority, before Mike's sync build if it fits (Matt, 2026-10-07).** Nearly all current false triggers are electronic sounds, not voices: an app's "boing", a TV turning on, notification tones. Two parts, in order. (1) *Playback suppression*, about a day: the app knows when the phone is playing audio (its own replies and timers included; `AudioManager` playback state), so the wake-word listener ignores that window and the second after it, and the microphone path asks Android for echo cancellation. Catches the phone's own sounds. (2) *A speech gate*, one to two days: a small pre-trained voice-activity model (Silero VAD, ONNX, about two megabytes, permissive license) runs on each audio frame before the wake-word model; frames with no human voice never reach it. Catches the TV and everything else that is not a voice, and needs **no training data from Matt** — it is pre-trained on speech versus not-speech in general. The personal verifier (Matt's voice versus other voices) is a separate, later step: it needs more positive clips of Matt saying "Hey Zynk" in ordinary rooms than the current set, and the new batch of about thirty false-trigger clips is evaluation material for both parts. Fetch the clips from the Pixel's share folder over ZynkLink during test K41. **Status 2026-10-19 (beta5): both parts shipped.** (1) The service watches the phone's own playback and ignores a detection during it or in the second after; an echo canceller is attached to the microphone stream and the log says whether the device enabled it. Stated trade-off: "Hey Zynk" does not wake the phone while the phone itself plays music. (2) Silero VAD v5 (MIT, 2.3 MB) runs on every frame; with no voice for 2 s the wake models are skipped, and a detection with no voice in the previous 2 s is ignored. Measured on the clip set before shipping: every one of 41 real wakes had voice in its last 2 s; 14 of Matt's 40 recent false triggers had none and would have been stopped; TV dialogue is voice and passes, as expected. Found and fixed in the same pass: KI-096 (the listener died after a false wake), and a wake followed by silence closes in 6 s instead of 30.
- ~~**Building on Windows from a clean clone fails**~~ ✅ *(CI builds Windows from a clean clone since 2026-10-03; the laptop has run CI builds since)* — CI builds Windows from a clean clone: the release workflow fetches the Vosk SDK itself, and the manual run on `sync-rebuild` (run 37156488135, 2026-10-03) produced a working installer that upgraded the laptop in place. What remains is the *local* clone: `npm run tauri:build` on a developer's machine still stops with `resource path lib\vosk\libvosk.dll doesn't exist` until `install.bat` has fetched the DLL. Small fix left: a BUILDING-WINDOWS note, or a build-script hint when the DLL is missing. Testers get binaries, so not a release blocker.
- ~~**Kits mechanism + the Kitchen kit**~~ ✅ *(built and in the 0.9.7 betas; what is left for the Kitchen stands under "Keeping track of what gets used in the kitchen")* *(v1.0; added 2026-09-07)* — **Built between 2026-11-27 and 2026-12-11 and in the 0.9.7 betas: the mechanism, the To-do list, the Grocery, Kitchen and Scanner kits, and the Diet snap-in.** The plan as first written: Opt-in, data-only packages that give the memory system a visible job: standing instructions injected while the kit is on, a memory namespace, four opening questions, quick-prompt chips, a Kits section in System Controls (between Snap-ins and Knowledge Base, with future kits shown grayed), an onboarding card, and "forget everything from this kit". The Kitchen kit (paid since 2026-12-03; Grocery is the free one): what is in the kitchen from three checklists at onboarding and from the grocery list's purchases minus "we're out of", what to make tonight from it within the way of eating, missing items onto the grocery list, recipes changed on request. Design and the full kit JSON in `labs/kits/KITS_DESIGN.md`. Shares the event-date change with the memory report. Estimate two days plus content. **Grocery kit (Matt's mother, 2026-11-26):** she wants a grocery kit most of all, so it comes first or beside the Kitchen kit: a running shopping list the user adds to by voice or text ("we're out of milk"), items grouped by store section, what is usually bought and when it last was, prices noted when the user says them, and the list read back or shown in the store; the Kitchen kit's "what to make tonight" would feed it. Same mechanism, second kit JSON; the two share the food memory namespace. **Meal-prep week plan (Kitchen kit, beta3; decided 2026-12-03, Matt asked where it was 2026-12-05: nothing of it is in beta2, no button, no prompt):** Matt's own need (financial-advice shows: meal prep is the saving; too much DoorDash). Proposed shape: a "Plan my week" line at the bottom of the Kitchen window beside "What can I make tonight?"; it asks two things once, how many meals to cook ahead and for how many people, and then proposes that many dishes from what is in the kitchen within the way of eating, chosen so they keep and share ingredients, with one shopping list of everything missing onto the Grocery list and a cooking order for the prep day; the plan is kept as a kitchen memory so "what's for lunch Wednesday" and "we're out of the chili" work by voice, and a dish cooked goes to the dishes-remembered list. Measured by the reply bench before it ships (it is an on-device prompt). To be built after the Diet snap-in's first cut, in beta3. **2026-12-18:** what was built from this was a week of dinners, one for each day. Matt set it aside and asked for meal prep as he had meant it, one dish cooked in a large batch and most of it frozen. See "Keeping track of what gets used in the kitchen" and "Planning your week in terms of food" below.
- ~~**"What do you know about me?" memory report**~~ ✅ *(build38–39, 2026-09-08)* — Shipped as "About me" in the Memory Manager: numbers, timeline by event date grouped by month, categories, tags (tap to filter the list), people/places/organisations/things, belief changes, kitchen, heard hands-free, tone, most recent; every line opens its memory. Not built: an "open questions" section (needs `temporal_status`) and a gaps section. Original note: The memory graph is visible but not yet useful to the user ("I stare at it wondering what good it is"). A generated report from the local data: topics and counts, recurring people and places, open questions, recent belief changes from the contradiction log, and gaps. Answers the transparency promise in one screen and gives the graph a job. Depends on the extractor emitting a real `event_date` (or null) — the single most valuable schema change identified by the 2026-09-07 analyst pass; without it "when" questions cannot be answered.
- ~~**Memory-extraction benchmark**~~ ✅ *(2026-10-25, `labs/memory_bench`)* — 128 cases (facts found, invented, junk, relationships) run against any backend; it chose the fine-tune (`docs/BENCHMARKS.md`). The standard benchmarks (IFEval, GSM8K, MMLU) were added on 2026-11-03 in `labs/sophro_eval`.
- ~~**More voice samples for the wake-word verifier**~~ ✅ *(superseded 2026-11-03)* — The verifier is taught on the phone from twenty wakes (see the verifier item below); no desktop retrain is needed.
- ~~**Android background power, in two parts**~~ ✅ *(both parts built: the battery exemption, and the on-device model unloaded after ten minutes without a call on a phone (`IDLE_UNLOAD_SECS` in `llm/local_models.rs`))* *(2026-10-07)* — (1) Done: the app asks once, from its second start, for the battery-optimization exemption (KI-087): without it ColorOS froze the OnePlus app after a few hours off screen and sync stopped until it was opened. If testers still report sync stopping, the fallback is a foreground service for sync with a permanent notification. (2) To address when the on-device model lands: a loaded model holds gigabytes of RAM and Android kills background apps holding that much, exemption or not. The model must be unloaded after a few idle minutes and reloaded on demand (seconds), so the background app is small again; the model only uses CPU while it is generating, so battery is not the issue, memory is.
- ~~**Create security@containai.ai**~~ ✅ *(settled: `SECURITY.md` went into the repository on 2026-12-15 and names GitHub's private report form and the project's contact address; the separate mailbox was not created)* *(Matt, in Bluehost; before SECURITY.md goes into the repo, 2026-10-07)* — the address SECURITY.md names for reports. Until it exists the page names the contact address the Contributing page already gave.
- ~~**`SECURITY.md` in the repo**~~ ✅ *(2026-12-15; planned for v1.0, Matt 2026-12-04)* — At the root: where to report a fault in private (GitHub's private report form, switched on the same day, or email), what to include, the answer promised within 72 hours, which versions get fixes, and what the privacy claims rest on. GitHub shows it under the Security tab once it is on `main`. The evaluators page that pairs with it is still to write.
- ~~**Enrichment parser must tolerate untidy model output**~~ ✅ *(2026-11-10; beta 5, seen 2026-10-17)* — The extras step skipped memory 2528 with "extras parse failed: trailing characters": the model wrapped its JSON in prose. Take the first complete JSON object out of the reply instead of requiring the whole reply to be JSON. *(Done: `parse_extras_reply` in `lib.rs` takes the first complete JSON object with `first_json_object`, as the relationship calls do; three tests.)*

### Technical Debt (deferred to v1.1+)
- **Real safety classifier** — current `toxic-bert` false-positives on clinical/grief language. Replacement options: Llama Guard 3 (GGUF via existing llama-cpp-2 bindings), LLM-delegated classification, or trust primary model refusals for adult modes. Thresholds raised to suppress false positives for now.
- ~~**Memory identity merge on first sync**~~ ✅ *(fixed 2026-10-01, 7f8693f: on pairing the joining device's rows move under the shared user id — KI-011)* — memories on the receiving device are not adopted into the synced namespace on first sync (KI-011). Requires identity merge step during first-sync handshake.
- ~~**Rotating startup tips**~~ ✅ *(a pool of sixteen tips with a "next" button, `App.jsx`; checked 2026-11-09)* — replace static tip with a pool that surfaces less-discovered features.
- ~~**Zynkbot self-documentation refresh**~~ ✅ *(2026-10-26, 3d0e34f: the in-app guides are compiled from `docs/`, so they follow it)* — KB seed docs have drifted from current features; missing Android support, Mistral, ensemble parallel mode, v0.9.x additions.
- **Relationship classifier prompt bias tuning** — over-picks `contradicts` for multi-valued attributes (phones, hobbies), under-picks `elaborates`. *(2026-10-25: `elaborates` has been folded into `related` since migration 0022, and the classifier is now call 3 of the rewritten pipeline, `ask_llm_for_relationships` / `ask_llm_for_links_only`; the on-device model's measured bias is "updates" for "related" and "related" for "none", 29–30 of 44 on the bench, handled for now by turning its "updates" into a card question. The next rewrite target is that prompt.)* Fix is prompt engineering + examples in `lib.rs::ask_llm_for_relationships` (reworked since: four link types 580eb71, worked examples for updates against contradicts b019784 on 2026-10-29; still the next rewrite target).
- ~~**Knowledge Base indexing progress indicator**~~ ✅ *(`kb:indexing_progress`, a chunk counter and bar in the Knowledge Base window; checked 2026-11-09)* — large document indexing gives no feedback; add progress bar.
- **Startup date reminder surfacing** — check for memories with dates in the next 7 days at launch and surface in the greeting. Memory system already extracts dates; this is a query + greeting injection.
- ~~**Cross-device conversation history sync**~~ ✅ *(sessions and messages travel through the outbox with `entry_hash`/`prev_hash`, `sync_outbox.rs` and migration 0013 — "one shared conversation across devices" in the CHANGELOG; checked 2026-11-09)* — ZynkSync syncs the memory graph only; raw conversation log stays local. Requires `entry_hash` deduplication, `prev_hash` chain handling, and FTS5 index maintenance on receive.
- **Multiple contradiction resolution** — only the first conflict is surfaced when a new memory contradicts multiple existing memories. Show resolution modal for each conflict in sequence.
- ~~**Word document (.docx) support in Knowledge Base**~~ ✅ *(2026-10-27, `word_docs.rs`)*
- **GPU conflict warning scope: desktop only** — suppress the Ensemble GPU conflict warning when `window.AndroidPaths` is present.
- **Model Management UI** — download/delete .gguf models from UI with progress indicators. *(2026-11-09: partly — the Models page downloads Sophro with a progress bar and can move or remove model files; the other downloadable models are offered only in the setup wizard.)*
- **Tooltips drawn by the page** — the hover hints are the operating system's own tooltips (under Mint-Y-Aqua: light blue, large, instant). Replace them with small dark tooltips drawn by the page with a short delay, the same on Windows and Linux. The long hint on the message box was removed 2026-10-29 as a stopgap. *(Matt, 2026-10-29)*
- **Auto-update notification** — detect new version and prompt to update.
- **A good voice of Zynkbot's own, on the device (Matt, 2026-12-10: "What's involved in a good voice built into Zynkbot? … Put it on the roadmap").** Today there are two speakers. Hands-free replies go sentence by sentence to whatever speech engine Android is set to, which on some phones is a plain voice. Read aloud in the app uses OpenAI's voice service, so the text leaves the device and needs a key. The aim is one natural voice that runs on the device, the same on Android, Linux and Windows, with nothing sent anywhere. What it takes: an open speech engine carried inside the app on all three platforms, a voice file offered as a download like a model, the hands-free path rebuilt to play the engine's sound in place of Android's (with its stop, its lead-in and the wake word's guard against hearing itself), Read aloud moved to it with OpenAI's voice kept as a choice, and the delay before the first word measured on a phone. One to two weeks. After v1.0. Until then a person can install another speech engine on the phone, and Read aloud has a choice of nine voices.
- **Indexing on the graphics card (Matt, 2026-12-10: "Put testing for using the GPU for indexing on the roadmap for after version 1. It's not important").** The sentence model that indexes documents and memories (`llm/local_embeddings.rs`, all-MiniLM-L6-v2 through Candle) runs on the processor by a choice in the code: on the desktop, sharing the card with the chat model once corrupted the card's state. To do after v1.0: measure how long indexing a long document takes on the processor and on the card, on the desktop first; retest the old fault; decide from the numbers. On the phone the library has no graphics support, so that would be a larger piece of work.

---

## v1.1 — Elder Mode + Parenting Mode + Proton Orchestration (after v1.0, 2027; was Q4 2026)

**Focus:** The first two modes taken to a production standard. Elder Mode first — cognitive support built on the memory graph that already ships — then Parenting Mode: safe AI interactions for children, family file sharing, and a parental review layer. Proton app orchestration rides along.

### Elder Mode — the first mode to a production standard

**Priority: Elder Mode is v1.1 in full (Matt 2026-10-22; the 2026-10-07 plan had a first simplified form in v1.0, and that moved here so that v1.0 is the on-device model). It is the first mode work after v1.0.** Elder Mode was originally ordered behind Child Mode on addressable-user-base reasoning. That ordering was wrong, and it is promoted ahead of Parenting Mode for three reasons:

1. **It is cooperative, not adversarial.** Nothing in Elder Mode has to survive an intelligent, motivated user trying to defeat it; Child Mode does. That makes this a UX and prompt-design project on a memory system that already works, rather than a security-enforcement project — a materially smaller and more predictable build.
2. **The hard part is already built.** Persistent recall, contradiction detection, and an editable record the user owns are exactly what cognitive support needs, and they ship today.
3. **The project's own testers surfaced it.** Raised directly by the lead beta tester, a retired IT director, around cognitive-support use cases.

**Current state in code:** `ContainmentMode::Elder` is a stub. The enum variant and match arms exist, with one gentle-redirect path gated at 0.85 confidence. It is not exposed in the UI, and there is no prompt layer, no settings surface, and no family-visibility surface. Everything below is unbuilt.

**Scope:**

- **Repetition without friction** — the same question asked five times gets the same patient answer. No "as I mentioned", no narrowing of tone on repeat. Needs a prompt layer that suppresses the companion-voice guidance discouraging repetition.
- **Memory as external cognition** — recall framed as a record the user owns and can check, not as the assistant knowing better. Answers cite the stored memory and its date, so the user can verify rather than defer.
- **Gentle contradiction** — contradiction detection already fires; in Elder Mode it asks rather than corrects, and never implies the user was wrong.
- ~~**Zynkbot's own timer and reminders**~~ ✅ *(shipped 2026-10-25 on branch `timer`, in 0.9.6: timers, alarms and stopwatch, with set, check and cancel by voice)* *(moved from v1.0, Matt 2026-10-23)* — Android lets an app set a system timer but not read how much is left, so "check my timer" in v1.0 can only open the clock screen. A timer Zynkbot runs itself answers aloud, keeps firing with the app in the background through the system alarm scheduler, and is the same machinery as medication-time reminders. About a day of Kotlin plus three voice phrases: set, check, cancel.
- **Alarms and timers shared between devices** *(v1.1, for Elder Mode; Matt 2026-11-09 — kept out of v1.0)* — An alarm set on one device exists only on that device. Carry alarms, timers and their cancellation through the ZynkSync outbox the way memories travel, so every device schedules what it receives with its own system alarm scheduler and a "stop" on one device silences the ring on the others. It matters for Elder Mode because a medication reminder has to ring on whichever device is within reach, and a family member's device can see that it was set. About a day: a synced table, outbox triggers, scheduling on receive, and stop traveling the same way.
- **Family visibility, elder as principal** — an optional window for a family member over ZynkSync. Consent and revocation belong to the elder, never to the adult child; summary-level by default, and never silent.
- **Usable with no settings screen** — depends on the Basic/Advanced split and guided key onboarding already listed under v1.0.
- **A light redaction layer, a basic form of HIPAA Mode** (Matt, 2026-10-01) — Social Security, card and account numbers stripped from anything that leaves the device for a cloud model, even though providers delete API traffic; carried over from the earlier Elder Mode note.
- **What an 80-year-old meets on the first day** *(Matt, 2026-12-11, from a walk through the app as that person: "everything you said that an elder 80-year-old user might do")* — Each of these stops someone before the app has done anything for them, and Elder Mode has to answer every one:
  - *The warnings at the door.* The Windows installer is not signed, so Windows warns against opening it, and a phone asks permission to install an "unknown app". Sign the installer, and say on the download page, in a sentence, what the phone will ask and why.
  - *No address made of numbers.* Joining two devices asks for an address such as 192.168.1.20. In Elder Mode a device is found by itself or by a picture code scanned with the camera; nobody types an address.
  - *No words of ours.* Kits, snap-ins, ZynkSync, ZynkLink, models and keys are not shown. Each is named for what it does ("Your grocery list", "Your other devices"), and where one of our words has to appear it carries a one-line explanation in place.
  - *No model to choose, and no large download to agree to.* The phone's own model is set up for them; nothing asks which.
  - *The two things first.* A reminder said out loud at its time, and the grocery list, are on the first screen. Everything else is behind one door.
  - *Listening, said plainly.* With "Hey Zynk" on, the first screen says in ordinary words that the phone listens for those two words all day, that nothing it hears leaves the phone, and that one switch on that same screen turns it off at any time.
  - *Someone to call.* The app names a person: the family member who set it up, shown with a button that calls them.
- **"We set it up for your parent"** *(Matt, 2026-12-11: "a great idea")* — A paid setup by video call: one sitting in which Zynkbot is installed on the parent's phone and computer, their reminders and grocery list are started, and the family member is shown how to help later. It is offered with Elder Mode, not before. It does not scale and is not meant to: it brings the first paying customers and shows, call by call, where setup is still too hard. Price and how the call is booked are not decided.
- **Pictures in search results** *(v1.1, with Elder Mode; Matt 2026-11-17: after v1.0, and seniors are the people most likely to want it)* — Asking about dog breeds should be able to show a Boston Terrier next to the other terrier being compared, not just describe them. Shape: when the model decides a picture would help (a "show me", a comparison of things that look different), the app runs an image search and shows one or two thumbnails under the reply, each a link to its source page. Needs an image-search backend: Brave Search and SearXNG both have one, DuckDuckGo's is unofficial; the cloud providers' own search tools return text only, so this is Zynkbot's search, not theirs. Things to settle first: a thumbnail is fetched from a third-party site, so the same privacy note as web search applies; a picture shown this way follows the same rule as attached pictures (held on the page, not stored) until the pictures-per-thread item under v1.0 is built; and the on-device model has to be able to ask for one, which is a prompt test. Safety rules settled 2026-11-17 (Matt asked whether pulling pictures from websites is dangerous; it is the same exposure as a browser showing a page, kept small this way): take the thumbnail the search engine itself serves rather than fetching from the original site; strict safe search, with no switch to turn it off in Elder Mode; JPEG, PNG and WebP only, with a size cap, never SVG; shown as a plain image, never stored and never sent back to a model unless the user attaches it.

**Reliability prerequisites.** These block Elder Mode, not v1.0. Cognitive support raises the cost of three known issues well above their current severity, and each must close before Elder Mode ships to anyone:

- **KI-061** — a timer set hands-free while the phone is asleep is confirmed aloud but never fires. A silent failure after a spoken confirmation is the worst failure this product can hand someone who is relying on it to remember.
- **KI-057** — a false wake trigger produced a memory out of hallucinated speech. A fabricated entry in the record of someone with memory loss is not cosmetic; nothing from a low-confidence wake path may reach the extractor.
- **KI-060** — an edited memory reverts after sync. If a correction does not stick, the record cannot be trusted as external memory. Covered by the ZynkSync outbox work.

**Open scoping question — decide before building:** whether Elder Mode addresses medication at all. Recall of what a doctor said, and when a dose was taken, is the most-requested capability and the one closest to regulated territory. The current HIPAA containment mode blocks dosing language outright, which would also block an elder's own recall questions. Whatever the answer, `DISCLAIMER.md`, the README, and the mode's own copy have to agree on it.

**Catch-up pass for on-device memories** *(after Elder Mode; Matt 2026-10-23, "not vital")* — memories and links made by the on-device model are tagged `local_llm`. When a stronger backend is reachable (a cloud key, or Ollama on the home desktop), re-run extraction and relationship classification over the conversation history those came from and fix what the small model missed or mislinked. Conversation history is already stored, so the raw material exists. Replaces the idea of a live "double-check" call, which would double the model work on the phone for a problem the dropped-types list already contains.

### Diet Mode — a food log that knows which day a meal belongs to

**Added 2026-10-20 (Matt, from using Zynkbot for dieting).** Not a separate app: a mode on the memory system, the way Elder Mode is. **Reshaped 2026-11-28 (Matt):** this is a full snap-in on a monthly subscription, not a kit: macro tracking, a food log, access to nutritional databases, weekly totals. Matt wants to use it for a keto diet first. The Kitchen kit's "Log what I just ate" and "How am I doing this week?" buttons were taken out of the kit on 2026-11-28 (Matt) and belong here: a dated meal log with the numbers the user states, weekly totals against the way of eating they chose, and "how am I doing this week" answered from the log, not from loose memories. The first test exposed a gap in the memory model that any dated-event use (meals, doses, symptoms, spending) will hit:

- **Memories carry only a created-at time, not an event date.** "Yesterday I had eggs" and "today I had oatmeal", stored minutes apart, land on the same day and are retrieved together by similarity and recency; a dinner suggestion then totals both days as one.
- **Design, to decide with Matt before building:** an explicit event date on dated memories, separate from created-at; relative phrases ("today", "yesterday", "this morning") resolved to a calendar date at extraction time instead of defaulting to now; queries about "today's intake" filtered strictly by event date, not recency; a memory with no date language at all asks once rather than guessing. This touches the memory data model, so it is a discussion, not a patch.
- Totals and suggestions (calories, macros, "what should I have for dinner") come after the date is right; without it they are confidently wrong.

**First cut built 2026-12-06 (Matt: "as you tell the Diet app what you had for breakfast, it checks against the downloaded USDA public table ... and put them in a chart showing the daily's usage with goals").** `diet.rs`, `kits/diet.json`, `DietModal.jsx`. Each thing eaten is one memory row in the `diet` namespace whose tags carry the day it was eaten (`day:2026-12-06`, resolved in code from "today", "yesterday", a weekday or a date, so the event date above is solved for this log without touching the memory schema), the meal, the amount, the food-table row and the numbers. The model writes `[kit:diet log | food | amount | meal | day]` and never the numbers; the app looks the food up in the bundled USDA SR Legacy table (`kits/foods_usda.tsv`, built by `labs/diet/build_food_table.py`) through a hand-made list of common names (`kits/food_aliases.tsv`: "bacon" is "Pork, cured, bacon, cooked, pan-fried", one slice is 8 g) and falls back to word overlap, marked unsure. Goals are the kit's answers. Food log rows are left out of ordinary memory recall; the Diet block of the prompt carries today, what is left and the last week. Works without the Kitchen kit and recommends it. **The app checks every log line itself** (`diet::said_they_ate`): on the reply bench the 4B model also wrote a line for "how am I doing today?" (copying its example, or the log, which would have entered the day twice) and filled in numbers nobody gave, so a line is kept only when the message is not a question and names the food, numbers count only when the message holds them, a false "Logged your lunch" is taken off, and a reply left empty is answered by the app with the day so far. Several foods in one line ("coffee with heavy cream") become one entry each. **Measured** (`labs/reply_bench/cases_diet.json`, Sophro 4B, three runs a case, scored after the app's check): 31 of 36. The five misses: two sentences that both eat and need a food or both need and buy one, one of which fails the same way with Diet off; "what have I eaten today?", which the model answers with lines and the app then answers itself; and "we're out of eggs" with Grocery and Kitchen on and Diet off, which got no Grocery line in two runs of three, a slip that was there before Diet and that no earlier case covered (the earlier sets run one kit at a time). Voice removal ("I didn't have the toast") is not offered to the model; an entry is removed in the window. **Online lookup by name and by barcode number, built 2026-12-06** (`diet_online.rs`; Matt: "a checkbox where if you check it inside the snap-in, you're allowing those searches"; "if you care, you can turn on your VPN"; "make it clear that when you're not actually looking something up, there is no data collection going on"). Kit answer `online`, off until checked in the Food log, with the text under the box saying what a lookup sends. On, `diet::log_one` asks Open Food Facts for a food the table has no sure answer for (nothing found, or a guess whose row lacks a word said) and takes the first product whose name has every word; an entry's "Look up online" searches a name or the digits of a barcode and the person picks. The product is kept as the food's own (`remember_product`: per 100 g, serving weight, tag `off:<code>`), so the next log asks nobody; amounts count servings, or grams when a weight is given. Entries carry source `online` and say what they were looked up as, with the way to pick another. A product sold only outside the United States and Canada gets its fiber added back to its carbohydrate, because labels there give carbohydrate without it and the log's net carbs take fiber off the total. Limits kept: 8 requests a minute against their 10, one request for each press of Search, none while typing. **The app's own catches, built 2026-12-06** after Matt asked whether "we're out of chicken" or "the chicken is bad" would work for a live test: on the bench the 4B model answered "we're out of chicken" with a remark and no line with Grocery alone and with all three kits on (it passed with Grocery and Kitchen, and "we're out of eggs" passed), and answered "the chicken is bad" with remarks only. `kits::out_of` reads what a message says the household is out of and `add_missed_out_of` adds the Grocery line the reply lacks; `diet::missed_removals` does the same for a food in today's log that the message takes back by name. Bench after: the six "out of" cases 6 of 6, Grocery set 37 of 44 with o01 and o02 passing, Diet set 38 and 37 of 43 with r01 to r07 passing. **Decided and built 2026-12-06 (Matt, after his first walk through Diet on the Pixel: "go ahead and fix the chicken is bad", "go ahead with automatic pick", "go ahead and fix the lookup box", "you have approval on the kit rows rule", "do the first 3. Weight ... I would definitely want it optional", "we're going to need a separate page to track progress"):** food that went bad or was thrown out counts as out of it (`kits::gone_bad`, foods the table is sure of only); a product is taken by itself only when its brand was named, otherwise the entry carries `pick:N` and the person chooses (`diet_online::best_branded`, `matching`); with the lookup off an unsure entry offers "Look this up online?" and the checkbox stays at the bottom; one rule for which kit rows stay out of the memory screens (`kits::SHOWN_AS_MEMORY` and `shown_as_memory`, held together by a test that found the SQL form dropping a row with no source type); My foods; the Progress page with optional weight (`diet::set_weight`, rows tagged `weight`); the log as a CSV file (`diet::csv`, `diet_export`). Found on the way and fixed: the phone's voice never said the app's summary after a kit line (`reply-note` event, `diet::logged_spoken`), and on the voice path the app's own checks read the hands-free preface with the words (they read `query` now). **Decided and built 2026-12-06, second round (Matt: "go ahead and build the scanner that way", "go ahead and create the description before buying card", "go ahead and do the slide out ... I wanted to be able to collapse the things that were running"):** the Scanner kit (bought once after the 7 free days; free for good with Diet; its own job is a scan onto the Grocery list and the numbers of a package; `kits/scanner.json`, `scanner.rs`, `ScanModal.jsx`); the description page a paid kit's card opens until it is bought (`KitsPanel.jsx`; `price`, `bonus`, `includes` in the kit files); the row of buttons above the message box folding into a tab (`KitRow.jsx`). Asked by Matt, answered and not built: scanning anything at all, as the shopping apps abroad do. Food from most countries works now. Things that are not food need a paid product database behind a key of ours, which means a server of ours between the phone and the lookup; the kit remembers a name typed once instead. **Still open for the Scanner kit:** its price is not in the store (`labs/kit_store`) yet; the Diet subscription check is not built, so "free for good with Diet" rests on Diet's purchase code for now. **Not built, for later:** the optional reminder when nothing is logged by a set time; saying a weight by voice. **Open (KI-116):** why two real packages scanned on the Pixel did not come through. **Decided (Matt, 2026-12-06):** barcodes are scanned by a scanner inside the app, not Google's (the app already holds the camera permission, and Play services cannot be counted on). **Decided 2026-12-06 (Matt: "they can contact me ... I didn't want everyone who uses Zynkbot to have to send their personal information"):** the app tells Open Food Facts its name, its version and the developer's contact address, the same in every copy. **Barcode scanning with the camera, built 2026-12-06** (`ScanActivity.kt`, `BarcodeReader.kt`, `diet::log_product`): the app's own scanner, CameraX and ZXing, no Google service and no new permission; the number read goes to the same lookup, the product is shown and logged by servings under the package's name. Not yet tried on a real package by Matt. **Second pass, not built:** the foods a person eats often offered first, a photo of a label, and the subscription itself (the snap-in rides the kits mechanism and is free while the store is not live). **Decided 2026-12-06 (Matt):** the online lookup is off until the user checks a box inside the snap-in, and the box says what a lookup involves: the food's name or barcode goes to Open Food Facts with the device's internet address, no account and nothing else; the numbers there are entered by volunteers and can be wrong, so a looked-up entry is marked as such and stays editable. The first-use text ("nothing is looked up online") changes when this is built. **Changing or removing an entry by voice, built 2026-12-06 (Matt: "go ahead and do the voice removal ... we might as well just complete the diet snap-in right now").** The model writes `[kit:diet remove | food | day]` or `[kit:diet change | food | new amount | day]`; the app keeps the line only when the message names the food and is not about a list (`diet::said_to_change`: "take bread off the list" and "we're out of eggs" stay with Grocery). Where the model writes a `log` line under a message that takes a logged food back or corrects it ("I didn't actually have the hash browns", "actually it was only half a cup"), which the 4B model did in every run, `diet::intent_of` turns it into the removal or the change, so the food is not logged twice. A third-person sentence ("my son ate three hot dogs") is refused by `said_they_ate`. **Measured** (cases r01 to r07 added; Sophro 4B, three runs a case, three bench runs): 35, 38 and 37 of 43, all seven new cases passing; the old 36 cases stood at 28 to 31 with the new sentence against about 30 with the old one, the difference inside the run-to-run noise. **From Matt's first use (2026-12-06), in this cut:** the window says "Tap an entry to change or remove it" and each row carries a chevron (he found the editing only from a report); the texts say to give the amount. **Decided and built 2026-12-06 (Matt):** net carbs (carbohydrate less fiber; a cup of cooked broccoli is 11.2 g total, 6.1 g net) on by itself for keto and low carb and by a checkbox in the goals (`Goals.net`, answer `net`), with fiber for the day shown either way; a correction made in the window is kept as the person's own food (`diet::OwnFood`, a memory row tagged `own`: a table row picked by hand, or numbers for an amount, scaled by weight or by count the next time) until "Forget my numbers for this food"; food log rows and the kept corrections are left out of the Memory Manager, Recent Memories and the namespace counts (`commands/memory.rs`). No migration: the rows were already apart by namespace and carry no embedding, so recall never saw them. **Controls proposed for the snap-in, waiting for Matt's pick:** a "My foods" list, export of the log as a spreadsheet file, an optional weight entry, an optional reminder to log. **Idea noted (Matt, 2026-12-06):** ask Proton about a VPN referral or partner arrangement after v1.0; not building or reselling a VPN before then; the lookup box can say whether a VPN is on.

**Scope of Child Mode:** Content filtering at the Zynkbot layer — controlling what the AI will discuss, not device-level lockdown. Device-level MDM (factory reset protection, app blocking) is a separate product track requiring Android Enterprise Device Owner provisioning and is out of scope for this release. What Parenting Mode delivers is a private, safe AI companion that a child can trust to grow with them, while giving parents visibility into AI interactions and control over content boundaries.

### Child Mode Enhancements

- **Content filtering overhaul** — move beyond the current proof-of-concept safety layer to a purpose-built child-appropriate classifier. Replace or supplement `toxic-bert` with a model that understands context: clinical/educational discussion of sensitive topics is allowed; glorification is not. Tuned specifically for child-appropriate interaction.
- **Age-appropriate response calibration** — system prompt and memory extraction adapt to the child's configured age range (e.g. 8–12, 13–17). Language complexity, topic framing, and example selection shift accordingly.
- **Parental Dashboard** — review Zynkbot interactions, view content that was filtered, adjust sensitivity settings. Access gated behind the parent's Zynkbot instance via ZynkSync pairing.
- **Parent/child ZynkSync pairing flow** — dedicated pairing UX for parent-child device pairs, distinct from the peer-to-peer sync flow. Parent receives a summary digest rather than full memory access, preserving the child's private relationship with their Zynkbot.
- **Educational Reports** — learning progress tracking and exportable summaries.
- **Custom topic controls** — parent-defined allow/block list for subjects; allow-list mode for younger children.

### Family File Sharing

- **Family ZynkLink group** — extend ZynkLink to support named family groups. Files (homework, photos, documents) shared into the family group are accessible to all paired family members.
- **Homework flow** — child shares a document from their device; parent's Zynkbot can see it, comment on it, or run KB search against it.
- **Family ZChat** — group chat across all family-paired devices; message history visible to all members.

### Proton App Orchestration — Calendar + Drive

Zynkbot orchestrates Proton's own official apps via OS-level hand-off (Android intents, standard file formats) rather than integrating with a Proton API — Proton has no stable public API for Calendar/Drive, and unofficial client libraries are too fragile to build on.

- **Calendar:** extract event details via LLM intent parsing (same pattern as timer feature), generate a `.ics` file or fire an intent opening Proton Calendar's "create event" screen pre-filled. One tap to confirm.
- **Drive:** "save this note to Drive" — write into a Drive-synced local folder if one exists, or hand off via Drive's own upload UI.
- Not Proton-exclusive: same approach works with any calendar/drive app that handles standard intents.
- Password manager (Proton Pass) integration explicitly out of scope.

- **Timeline: spoken and typed future dates (after beta3; possibly after 1.0).** Today the About me timeline lists only things that already happened: the memory pipeline drops any event date later than the day it was said (KI-066), because models invented dates for undated statements. Planned: keep the "no date unless the words state one" rule but allow dates ahead, so "I'm driving to Maryland on the 24th" lands on the 24th, spoken or typed; a tip on About me and in the docs saying a stated date goes on the timeline; tests that "next Tuesday", "on the 24th" and "September 24th" all resolve, dictated and typed. This is the hook for the Proton Calendar integration below (Matt, 2026-09-20).

- **"Open with Zynkbot" from the phone's Files app (after beta3).** Tapping a photo or PDF in the Files app should offer Zynkbot, and choosing it opens the app with the file attached to the composer. Needs a file-handling entry in the manifest, delivery to the page whether the app is running or cold-starting, and tests for both. For beta3 the in-app route ships instead: an Attach button in the file browser for the phone's own Zynkbot folder (Matt, 2026-09-20).

- **Contradiction dialog: dictate the explanation (after beta3).** The "resolve with an explanation" field takes typing only; it should offer the microphone like the composer does (Matt, 2026-09-20).
- **One voice (after beta3).** Replies are spoken by three different engines today: OpenAI's speech service for Read aloud and in-app spoken replies, Android's built-in engine for screen-off "Hey Zynk" answers, and Vosk is speech-to-text only. When an OpenAI key is present the screen-off path could use the same OpenAI voice; without one, Android's engine stays (Matt, 2026-09-20).

- **Wake word: noise-adaptive threshold (after beta3, Matt's idea 2026-09-21 — KI-069).** Distinct from the verifier-gating plan below: instead of (or alongside) checking who's speaking, raise the wake detector's own confidence bar only while the recent ambient noise floor is elevated, and relax it back to normal when the room is quiet. The thing this replaces, a fixed lockout or cooldown after a miss, was tried and rejected the same day it was proposed: Matt's own first attempt fails to wake the phone roughly a quarter of the time, so anything that blocks a retry after a miss — regardless of mechanism — breaks real use the same way strict mode did. Needs a working definition of "ambient noise floor" from the audio loop's own level readings (already logged every 2 s while listening) before there's anything to build.

- **Wake word: the owner's verifier as the TV gate (after beta3).** Strict mode is switched off in beta3 (`STRICT_MODE_ENABLED = false`): it locked the owner out after three ordinary misses. The verifier is a logistic regression over the wake detector's own 16×96 embedding window. The 09-14 one rejected 13 of 17 real wakes because (a) 1,536 of its 1,728 inputs are the window laid out frame by frame, so the same word said a little faster or fired a frame later looks different, and (b) all 33 positives came from two sessions on one day. Plan, in order: 1. collect 30+ real clips from ordinary use over several days at different distances and volumes (page-answered wakes count as of 2026-09-20), plus the `.false`-labeled clips as negatives; 2. change `labs/wake_verifier/train.py` to use only the 192 pooled features (per-dimension mean and max over the window; `WakeVerifier.score` already accepts that shape) and to read the `.real`/`.false` labels instead of date globs; 3. pick the threshold from cross-validation so at least 95% of real clips pass, and report how many false clips it stops at that threshold; 4. run it on the phone log-only for a week and count, from the log, how many answered wakes it would have rejected; enforce only if under 5%. 5. Once that holds, the real payoff Matt described 2026-09-21: separate the two jobs cleanly — loosen the wake *detector* (lower threshold/consecutive-hit requirement) so fewer real "Hey Zynk"s are missed, and let the *verifier* alone decide whether to actually answer, scored on the whole captured question, not just the 1.3 s trigger clip (more voice to work with, likely more accurate than what's scored today). A false wake still costs a chime and some listening either way; the verifier's job narrows to "was this worth answering," not "was this the wake word." Honest caveat carried over from `labs/wake_verifier/VOICE_LOCK_EXPERIMENT.md` (2026-09-13, never run): step 3 above proves the verifier recognizes Matt; it says nothing about how well it rejects a television or another voice, which that file proposed testing and nobody has. Even unmeasured, gating responses this way is a strict improvement over today, where nothing checks the speaker before answering at all — but it is "answers mostly you," not a lock, until that second test happens. Two listening faults seen 2026-09-20 to look at alongside: a wake whose follow-up listening produced one word ("You") instead of the question, and one that ran 34 s on a YouTube video's audio (78 words) before the word-count gate rejected it.

- **Live dictation transcript, like a chat text box (after beta3, not important).** Today: tap the mic, speak, tap stop, the finished transcript appears once, then send. Wanted: text appears as you speak, with a level/waveform indicator, editable before sending — Matt described a text-input app where it works that way (2026-09-20). Partly built already for Vosk: the Kotlin bridge already emits live partial text on every phrase (`window.__voskPartial`, `VoskBridge.onPartialResult`), but the composer never subscribes to it — it is cleared and ignored in `useVoiceInput.js`. Wiring that up gets live text for offline (Vosk) dictation. OpenAI Whisper dictation records the whole clip and sends it once you stop, so it has no partial text to show without switching to a streaming transcription endpoint — a separate, larger change. Raised again (Matt, 2026-10-20): the Claude app does exactly this — the words appear as you dictate, then one tap on Send sends them; wanted the same with Zynkbot's Send button. **Done 2026-10-20 (0.9.6-beta5):** Vosk dictation shows the words in the box as they are recognized, on Android and on the desktop, at the spot where the cursor was; the finished transcript takes their place, then Send. Whisper still shows the text only at the end. Same build: a Copy button appears in the box whenever it has text, because Zynkbot is the dictation tool on Linux and on GrapheneOS, where the keyboard has none, and the text usually goes somewhere else (Matt). Bigger idea noted, not scheduled: a Zynkbot keyboard (Android input method) so the same offline dictation works inside every app. **Whisper (OpenAI) live text, decided 2026-10-20 (Matt):** Whisper hears the whole clip only when recording stops, so it cannot show words live. Chosen approach: Vosk shows the words live while recording, and Whisper's cleaner transcript replaces them when it comes back; a few hours of work, next up. OpenAI's Realtime streaming transcription (a separate, open-connection service) would do it natively but is a day or two and is not planned unless there is time to spare.

### Your Zynkbot from any browser (idea, Matt 2026-11-03; after v1.0)

Reach the Zynkbot running on your own desktop, with all its memories, from a web browser anywhere: a hotel, a friend's computer, a phone without the app. Matt had assumed there was no secure way; there is, because the desktop is already a server (its own HTTPS with certificates pinned at pairing, which is how the phones talk to it). What is missing is reaching it from outside the home network and serving the page to a browser.

- **Not the way:** forwarding a port on the home router. The desktop would be on the public internet.
- **Private tunnel (simplest):** WireGuard, or Tailscale, which is WireGuard made easy. The user's devices join a private network that follows them; a browser or the app reaches the desktop as if at home; nothing between can read a byte. Zynkbot's change is small: the desktop serves its own front end (already a web page) to a browser session that signs in with a pairing code, the way a phone does.
- **Encrypted relay (self-contained):** a small server, ContainAI's or anyone's, that forwards only encrypted bytes between browser and desktop, keys set up at pairing, so the relay cannot read anything (the zero-trust constraint above). More work; no third-party software for the user to install.

What it is not: Zynkbot loaded "online". The model, the memories and the keys stay on the desktop; the browser is a window onto it, and when the desktop is off, so is Zynkbot. Decide tunnel versus relay when it is scheduled; the tunnel route could ship as documentation plus the browser session alone.

**Leaving nothing behind in the browser** (Matt, 2026-11-03: a public terminal). The page is served with no-store, so nothing is cached between visits; memories and replies travel as data for the page, never as files; the sign-in lives only in the page's memory, never in a cookie or a saved form, and expires after a few minutes idle; the recommended use is a private window. What that cannot cover is the machine itself (a keylogger or screen recorder on a public terminal sees the session), so the feature is described as "your Zynkbot from your own device on any network", and a borrowed machine as something it tolerates.

### "Hey Zynk, lock my phone" (idea, Matt 2026-12-06; after v1.0)

Matt, on learning that an assistant can be told to lock a phone that has just been snatched: "That should go on the roadmap." Said within earshot, the phone locks at once; the wake listener already runs with the screen on or off, so the phrase is one more entry in `VoiceCommands.kt`, answered natively with no model call.

What it needs: Android lets an app lock the screen only as a device administrator (`DevicePolicyManager.lockNow()`) or through an accessibility service (`GLOBAL_ACTION_LOCK_SCREEN`, Android 9 and later). Either is a permission the user grants once in system settings, offered the first time the phrase is said and never asked for at install, and Google Play asks for a declaration for either. No voice check: locking does no harm whoever says it, and the person holding the phone may be the thief. Not assessed yet: which of the two permissions Play accepts more readily for this one use, and whether the lock should also stop a spoken reply that is under way.

### Tools: Zynkbot makes and keeps things (Matt, 2026-12-06; assessed, not scheduled)

Matt, using Zynkbot for a real task: he pasted search results into a thread, wanted them organized into a list and saved, and there was no way to save. "There's a whole set of tools that we would want to enable eventually ... that's probably a huge task. I just want your assessment."

Assessment: it is not one task, and the first piece is small.
1. **Save a reply as a document** (built 2026-12-06 on Matt's go: the Save button, "save that as a document called X", and one sentence for writing and saving; `documents.rs`. Not built: adding it to the Knowledge Base in the same step). A "Save" beside Copy on any reply, and "save that as a document called X" caught by the app the way kit lines are. The file goes where the food log's file goes (the Zynkbot folder; the phone's Zynkbot share) and can be added to the Knowledge Base in the same step. No tool-calling by the model is needed: the model already writes the list, only the keeping is missing. This is what he hit.
2. **Documents kept by talking** (medium, after v1.0). A kit whose items are named documents: "add this to my outreach list", "show me the outreach list", edited in a window like the Grocery list. Rests on the kit mechanism as it is.
3. **Tools the model chooses** (large, later). The kit line (`[kit:grocery add | milk]`) is already a tool call that the app checks and carries out. The way forward is more of those, each a fixed action the app runs, shows and can undo, and each obeying the containment mode. Not an open-ended agent with a shell. The on-device 4B model is weak at choosing among many tools (the bench shows it with three kits), so each addition is measured. Calendar, mail and other apps come last, one snap-in each, with its own permission page.

### The Kitchen kit: meals you made, and a personal cookbook (Matt, 2026-12-06)

Matt, 2026-12-04, asked whether Zynkbot should ask the next day how a meal went ("any notes, less paprika?"); a message a day later was advised against and a line at the top of the Kitchen window proposed. 2026-12-06: "yes, go ahead and implement it, along with a section that can ask for any changes. In fact, should we have a section of stored recipes or meals that can be edited? A personal cookbook?"

- **Built 2026-12-06: Meals you made** (`meals.rs`, `KitchenModal.jsx`). One row per dish in the kit's namespace: the day last made, how it went, what to change next time. The window asks about the newest dish with no answer. The model is told the last eight dishes and how each went (`meals::line`), with a dish not wanted again named apart as a thing never to suggest, and a dish's note only when the message names the dish, placed last of everything the kits say (`meals::note_for`). Three wordings were measured before this one. Every note in the line: the phone's model put one dish's note on another. The note inside the Kitchen kit's lines: passed on the bench, and in the running app, with a full kitchen checked and Diet on, the desktop's model ignored it twice. A dish listed as "would not make it again": the phone's model suggested it with three kits on. Kitchen set with eight new cases (two with Grocery, Kitchen and Diet on together), three runs each, run three times: 11, 12 and 12 of 12; the one miss was a dinner from the pantry that did not use the ingredient the case looks for. Seen and not fixed: with dishes in the list the model leans toward a dish made before even when an ingredient for it is missing (tacos with no tortillas); it once said a dish was "made last week" with no date given; with three kits on it sometimes answers about "the user" instead of "you"; and the case with no dishes in it, "can I make pancakes?" with flour on the list, answered "yes" in two runs of three on one day and in none on the runs before, on the same prompt.
- **Next, small, not built: say it.** "I made chili tonight", typed or through "Hey Zynk", entered as a dish by the app the way "we're out of chicken" is caught. The risk is the sentence's other meanings ("I made a reservation for dinner"), so the thing made must be a food the table inside the app knows.
- **Built 2026-12-09 on Matt's go: recipes** (`recipes.rs`, the Recipes section of `KitchenModal.jsx`). He had asked: "we need a recipe section for the kitchen. I just made a meal ... out of what's available in the kitchen, and if it's good, I'd like to be able to save it as a recipe." "Save that as a recipe" is carried out by the app, which keeps the reply word for word and says so only after the row is written; the Kitchen window lists, shows, changes, removes and adds recipes; "show me the chili recipe" gives back the saved text; a cloud model can hand over several at once between marker lines. The wordings measured and dropped are in the CHANGELOG and in `recipes::line_for`.
- **What is left of the cookbook, none built.** (1) The app checking a recipe's ingredients against the kitchen, so that "can I make it tonight?" is exact and the model on the device can safely offer a saved recipe when asked what to make: told the names without that check, it said the kitchen held ingredients it did not. This is the next step and the larger one. (2) Scaling and changing a saved recipe by asking ("for two", "keto"), kept as a new recipe or in place of the old. (3) A "Made it" link on a recipe that enters the dish under Meals you made. (4) One recipe that ships with the kit as a worked example. (5) A wording trial so that GPT copies a recipe word for word when saving several at once; it now often rewrites it as a list of ingredients and steps, amounts kept. (6) Saving several at once with the model on the device, which today gets the app's note that nothing was saved.

**Which tools next (Matt, 2026-12-06, after Save was built: "Are there other tools that Zynkbot should now be equipped with? The ability to move files around or something?").** On the roadmap by his word: adding a saved document to the Knowledge Base in the same tap, and changing a saved document by talking (item 2 above). My order for the rest, none scheduled:
- **Share a reply to another app** (small, Android first). A Share beside Copy and Save that hands the reply's text to the phone's share sheet. Matt dictates into Zynkbot to have text corrected before it goes anywhere else; this takes the copy-switch-paste out of that.
- **The Zynkbot folder by asking** (small). "What documents have I saved?", "rename launch sites to launch plan", "delete the second copy" (asked back before it deletes). Only inside the Zynkbot folder, where every file is the app's own.
- **Reminders that are not timers** (medium). "Remind me Friday to call the dentist" handed to the phone's own calendar or clock, the way timers are now.
- **Not planned: files anywhere on the device, or commands.** Reaching outside its own folder needs the broad storage permission that was taken out for Google Play (2026-09-07), and an assistant that can move or delete any file is the opposite of what the containment modes promise.

### Snap-ins in two families, and who the first professional one is for (Matt, 2026-12-06; asked, not decided)

Matt: the original plan divided snap-ins into personal and professional (section v3.5 below); with progress this fast, follow it now? And the first professional snap-in: a therapist's, a nursing home's (he holds a medical assistant certificate, and Elder Mode is planned), or one for programmers, to reach the communities where developers try each other's products. "It would have to be really good."

My view, for him to decide:
- **Two families: built 2026-12-06 on Matt's go** (the two headings, and `family` in the snap-in's file). As first proposed: **yes, as shelving.** A `family` field in the kit file and two headings on the Snap-ins page. It costs an hour and changes no engineering. Diet is the first personal one.
- **A programmer's snap-in as a coding helper: no.** That is the most crowded field in AI, and Zynkbot would be measured against tools built by hundreds of engineers. What developers would value from Zynkbot is what only it has: a memory they can see, on their own machine. Two things would be good and are within reach: (1) a page that shows how to **write your own kit**, since a kit is one JSON file; (2) Zynkbot's memory offered to the coding tools they already use, as a local MCP server, read-only at first: "what did we decide about the sync protocol, and why" answered from Zynkbot's memory inside their editor. That complements their tools instead of competing with them.
- **Developers bring attention more than income.** Stars, word of mouth and contributors, yes. The people who pay for kits are households. Both matter; they are different goals.
- **The first professional snap-in that fits what is built: elder care at home**, for a family looking after a parent, ahead of a nursing home as an institution (long sales, compliance) and ahead of a therapist's (clinical claims; Matt set it aside for v1.0 on 2026-12-03). It stands on Elder Mode, Grocery, Kitchen, Diet and "Hey Zynk", and on what Matt knows.
- **Timing:** v1.0's list is long. Decide the direction now, build after v1.0. The kit-writing page is the one piece cheap enough to do before.

### Zynk Bridge: Zynkbot's memory for the coding tools developers already use (decided 2026-12-09, Matt; built right after beta 3)

The developer piece of the section above has a name and a place in the order. **Zynk Bridge** (Matt: "You can go ahead and call it Zynk Bridge"; "Code Connect", his first thought, is already the name of another company's developer feature, so it was not taken). What it is: Zynkbot's memory offered to a coding tool over the Model Context Protocol, on the developer's own machine, read-only at first: "what did we decide about the sync protocol, and why" answered from Zynkbot's memory inside the editor. **Paid once, not a subscription** (Matt, 2026-12-07 and 2026-12-09): developers bring attention more than income, and a monthly fee for something that runs on their own machine would be resisted. **When:** after beta 3 is out, and after the two things Matt named as more urgent, the app on Google Play and the first users. A few days' work. Not designed in detail yet: which memories it may read (a namespace the person chooses, never HIPAA-mode content), and how it is switched on.

**A first shape, put to Matt on 2026-12-23 and waiting for his yes.** A small read-only helper that comes with Zynkbot on a computer and is started by the coding tool on the same machine, with no port opened. One page in System Controls holds a switch that is off at first, a checkbox for each memory subject, and the line to paste into the coding tool. A tool is offered three things: search the memories with a question, read one memory with its date and its links, and list the recent memories of one subject. Nothing is written, changed or deleted. It is off in HIPAA mode and Child mode. The page lists each time the bridge was asked, with the time and the number of memories handed over, and says plainly that what the bridge hands over goes to the coding tool and from there to that tool's AI company. Reaching a Zynkbot on another machine over the pairing is left for a second step. Memory add-ons for coding tools exist already; what this one brings is the memory the person already builds in daily use, kept on their own devices.

**The second subscription (Matt, 2026-12-09, asked; my view, not decided).** Diet is the first. Matt: a second one could aim at coders, or be "a third entire app in a different field, like therapist". My view: not coders, for the reason above; care for a parent at home, standing on Elder Mode, is the one that fits what is built, so Elder Mode staying first after v1.0 is also the road to it.

### Outreach, right after beta 3 (Matt, 2026-12-11)

The first job once beta 3 is up. Individual letters to people and groups who work on privacy, data protection, offline education, humanitarian aid and local-first software, asking for their judgment of the design and not for promotion. The documentation is audited first, because every letter points at it. The wording stays "Free. The code is public."

### Setting up for the first time, and a tour of each feature (Matt, 2026-12-11; before version 1.0; built the same day except the backup step)

Matt, the same day he set version 1.0 at "what exists today": the setup a newcomer meets is one of the basics, and belongs before 1.0. Four parts.

- **The first run says what works with nothing.** Zynkbot works with the model on the device, and nothing leaves it. That is said first, and a person can stop there.
- **One key, if they want a cloud model.** The walk takes them through getting and entering one key, OpenAI's first, because that one also serves dictation, reading aloud and Child mode. It says what a key costs in plain words: about 5 dollars to open the account, and after that only what is used, so a model that is never asked is never charged for. It then suggests taking a minute to add the others, for the same reason.
- **Backup, in the same walk. Not built:** it waits on Zynk Backup being live. Setting up where the backup goes is part of the first run, not something found later in the Memory Manager.
- **A tour of each feature.** One button opens a slideshow: for each feature, what it is for, how to set it up and how to use it. The backup introduction of 8 December (ten screens of words that turn by themselves) is the pattern; this is the same thing for the whole app, a feature at a time, and it can be played again at any time.

### A Topics button in History (Matt, 2026-12-12; decided 2026-12-16: after version 1.0)

A button in conversation history that says what a long thread was about: its topics, or a short summary. Thread names became a list of topics on 2026-12-12; this is the next step if those names turn out not to be enough. Matt is using the new names first.

Decided on 2026-12-16 (Matt: "Put the topics button on the roadmap for after version 1.0, unless we run into more issues with locating things in conversation history"): it waits until after version 1.0. If finding things in the conversation history gives more trouble before then, it comes up again sooner.

What is settled if it is built: the model on the device does it by default, so a thread goes nowhere to be summarized. When the person has a cloud model selected and taps the button, that model does it, with one line saying the thread is being sent to it. Not yet measured: whether the model on the device can summarize a long thread well. If it cannot, the button says so.

Added 2026-12-18 (Matt): the same summary when you ask for it in the conversation, "summarize this thread" or "what have we covered here", typed or spoken, with no button needed. One function makes the list of topics and the summary, and the button and the question both call it. It came up over a long thread: past about 80,000 characters a cloud model gets the thread's first message and its later part, and nothing of the middle. A stored summary of the part left out could go along in its place.

### Keeping track of what gets used in the kitchen (Matt, 2026-12-18; before version 1.0)

The Kitchen knows what came in: a scan, "put six pounds of hamburger in the freezer", an item bought from the Grocery list. It learned that something was used only when the person said so, and people do not naturally tell an app that they used a pound of hamburger. Matt met it the same day: Plan my week built a dinner around a brisket he had already eaten. "We need a better way to track when someone uses the things in their kitchen, because that's a hole." He moved it before version 1.0: "the snap-in should work well before the actual version 1."

Built on 2026-12-18:

- **Asked when the app knows a meal happened.** After a dish is made, the Kitchen window asks once whether it used up each thing the dish is named for.
- **Meal prep, in the place of Plan my week.** A week of dinners was not what Matt had asked for: "What I had wanted was a way for you to look at what was in your kitchen and then do meal prep, where you cook a large amount of chili, freeze most of it." The Kitchen window's Meal prep button asks for two or three dishes worth cooking in a large batch from what is in the kitchen, with what each uses, what would have to be bought and about how many portions it makes. Nothing goes on the Grocery list for a suggestion. The person says which one, and its recipe for the batch comes back. After the dish is cooked and added under Meals you made, the Kitchen asks whether it used up what it is named for, and then how many portions went in the freezer; the app keeps that count, and each frozen portion is a dinner with no cooking. The model is told what to do only with those two messages; nothing was added to what the Kitchen kit says with every message.

Built on 2026-12-23 (decided by Matt on 2026-12-18; on the box as built: "it is approved"):

- **A date on perishables, and "Still there?".** Every thing in the fridge and the freezer carries the day it came in. After a week in the fridge or three months in the freezer the Kitchen window asks "Still there?" once, with Yes and Gone, and the two buttons that propose dishes leave the thing out until it is answered. Matt: "It will also be a reminder to help people throw old stuff out of their fridge." A checkbox under the lists turns the asking off.

Not built, and waiting until people use the Diet snap-in (Matt, 2026-12-23: "We also might just be trying to offer too much here and build a feature that should be on the roadmap for if people ever actually start using the Diet app first"; then: "Let's keep what is left on the roadmap"):

- A meal logged in Diet asks the same question as a dish added under Meals you made. When it is built it comes with a checkbox of its own that turns the question off (Matt: "as long as there's a clear checkbox to disable those questions. I don't want the app to be annoying."). A meal that is only said in the conversation asks nothing: the Kitchen's sentence forms were taken out on 2026-12-20.

What stays true: no nagging, nothing asked twice, and the lists stay editable by hand.

### Planning your week in terms of food (Matt, 2026-12-18; a possibility for after version 1.0)

Built on 2026-12-07 and in the betas until 18 December: a section of the Kitchen window called This week, with today and the seven days after it, and a Plan my week button. Zynkbot suggested one dinner for each day, dishes the person liked first; each was kept or dropped, a kept one could be typed over, and Made it moved it to Meals you made.

Matt set it aside on 2026-12-18. It was not what he had asked for, which was meal prep, and of the week itself he said: "Planning out your whole dinner might not really be practical because I'm not sure that everybody has everything in their kitchen at any given time to plan out a whole week's worth of meals." With Meal prep in the window as well: "2 planning features is confusing, especially for a first launch." He asked for the code to be saved and marked here.

It is all still in the code, switched off in two places: `WEEK_PLAN_IN_APP` in `src-tauri/src/meals.rs` (while it is false the model is told of no plan and asked for none, and a plan line in a reply is not applied) and `src/utils/weekPlan.js` (the window shows no This week). Its tests still run with the switch on, so it stays working. Dinners already planned stay in the database and are not shown.

If it comes back, to settle first: how it sits beside Meal prep without being a second planning feature, whether a week is planned from what is in the kitchen or also from a shopping trip, and the fault that was open when it was set aside (a suggested dinner for a day outside the eight shown had nowhere to appear).

### One switch for the model: use the best one available (Matt's idea, 2026-12-20; after version 1.0, for Elder Mode first; not designed)

Matt: "Just a checkbox so that the elderly person doesn't have to think about which model to use."

**What exists today.** The person picks the model on the Current Model page: a cloud model by API key, a model served by Ollama, or the model on the device. Someone who does not know what a model is has to choose all the same.

**The idea.** With the switch on, Zynkbot picks from what it can reach at that moment. With a key and a connection, that is a cloud model. Where a large model is run across several machines (ZynkCluster, which is research today and not part of a release), in a hospital for example, it would be that one. At home with no connection, it would be the best model Ollama has there, or the model on the device.

**To settle before it is built.** What "best" means and who sets the order, most likely the person who sets the device up, once. The switch must not move a question from a model on the device to a cloud model unless that was chosen: where a question goes is the privacy choice Zynkbot is built around. And the app has to say which model answered.

### About me also tracks your kits and snap-ins (Matt, 2026-12-21; a possible feature for after version 1.0, not designed)

Matt: "put that on the roadmap as a future potential feature. Having About Me also track your kits and snap-ins."

**What exists today.** The About me page in the Memory Manager is a report on what a person's memories say about them: counts, people and places, a timeline. It has no part of its own for the kits and snap-ins.

**The idea.** A part of the page for what the kits and snap-ins keep: the Grocery list, the To-do list, the kitchen and the food log. Nothing is designed, and until then the page stays as it is.

### Forgetting a whole subject at once (Matt, 2026-12-19; after version 1.0, not designed)

Matt: "We need a way to let a user purge something from the memory system that they don't want without trying to go back and isolate individual memories, because once it reaches thousands of interconnected memories, that's going to be impossible for a user to do."

**What exists today.** The Memory Manager searches by a word, in a memory's text, title and tags. On a computer, "Select All" then checks every memory found and one Delete button removes them all, after one question; the deletion travels to the other devices by ZynkSync. Since 2026-12-19 a phone has Select All too (KI-236).

**What is missing.** A word finds only the memories that contain it. A subject is wider than its word: a memory about the same thing in other words is not found, and neither is one that is only linked to a found memory. What a kit was told (a way of eating, for example), a kit's own rows such as the food log, and past conversations are kept in other places and are not touched by a deletion in the Memory Manager.

**The shape of it, to be designed.** The person names the subject once. Zynkbot gathers what belongs to it by meaning as well as by word, shows the whole list before anything is removed, with a way to leave single memories out, and says where else the subject is kept (a kit's answers, the food log, conversations). Then one confirmation removes it on every device. Whether "set aside for a while" should exist beside "delete" is part of the same design: a way of eating a person pauses is not one they want gone for good.

### A Restore that offers cleared memories back (Matt, 2026-12-17; after version 1.0)

A restore leaves a memory deleted when it was deleted after the backup was made (KI-094). That is right for a single memory someone removed on purpose, and hard on someone who pressed Clear All and then wants the backup back (KI-198). Later: when a restore meets memories deleted since the backup, it says how many and asks whether to bring them back too. Not a priority; the Storage panel says plainly what Clear All does.

### A favorite that holds a whole meal, in the Diet snap-in (Matt, 2026-12-17; after version 1.0)

A favorite holds one entry of the food log today: "chili" is one favorite, and "two eggs and three slices of bacon" is two. A favorite that keeps a meal of several foods and adds them all with one tap comes after version 1.0.

### A De-Google kit: a guide, before any integration (Matt's idea, 2026-12-12; held until the project has a large following; not designed)

A kit that walks a person through relying less on Google, one step at a time, and keeps track of which steps are done. Matt: "A guide to de-Googling your life." Three parts, and only the first two are in the kit at the start:

- **Keeping Google's services apart on your devices,** so they are not tied to each other unless you want them to be. This is the device-separation idea of 2026-11-18, further down this file, as written steps first.
- **Setting up Proton and starting to use it:** mail, calendar, storage, passwords, in an order a person can follow over a few weeks.
- **Zynkbot working with Proton** is the Proton section of this file and comes later. The kit only guides.

How it would be built: a checklist kit with the guide's pages shipped in the app, so the model on the device answers questions from them. Every step that can lose something (purchases, photos, a mailbox) says to make a copy first.

**When (Matt, the same day).** Not at version 1.0. It waits until Zynkbot has a significant following, a number not yet set, because it picks a fight worth picking only with people behind it. If the following levels off at a few thousand and stays there, the kit is offered then.

**How it is paid for (Matt's thought, not decided).** Not a monthly charge: the guide does not change every month. Bought once, with a small charge for a new edition when Google's changes make one necessary, and the notice says why the edition was needed. The edition a person has keeps working.

Rules for the wording, agreed the same day: steps and facts that can be checked, each with its source; opinion is marked as opinion; Google's name is used only to say what a step is about, never its logos; any tie to a company the guide recommends is stated. The pages need a date and a re-read twice a year, because the settings they describe move.

### The Scanner kit for things that are not food (Matt, 2026-12-12; after version 1.0)

The lookup asks a food database, so soap or batteries come back unknown and are named by hand once. The step agreed: when the food database does not have a barcode, ask the same non-profit's sister databases for household products, cosmetics and pet food, and Open Library for a book's number. Same privacy as today: only the barcode number is sent. Coverage is thin, and that is accepted. Ruled out: a commercial barcode service, which would charge per lookup and see every scan (Matt: "We don't want a barcode service that collects data").

### A second look at new memories, and a tidy of old ones (Matt's questions, 2026-12-12; measured, not built)

"Would there be any value in having the onboard model check when memories are created if they are correct?" and "should we do some kind of audit ... and do a discard of all obviously irrelevant memories?" Measured the same day on the memories the on-device model wrote from the standing 88 messages, two runs of them together: 127 that the case set wants and 10 that it does not. A judge was asked about each one, with one wording per question and one run.

| Judge | Question | Wanted, wrongly dropped | Unwanted, dropped |
|---|---|---|---|
| The on-device model | Does the message say this? | 121 of 127 | 10 of 10 |
| The on-device model | Should it be kept? | 46 of 127 | 4 of 10 |
| A cloud model | Does the message say this? | 23 of 127 | 6 of 10 |
| A cloud model | Should it be kept? | 30 of 127 | 10 of 10 |

- **No automatic second pass.** The on-device model cannot judge: it is tuned to write memories, not to grade them. A cloud model found every unwanted one, and also threw out about a quarter of the good ones. Most of those were short-lived things the app keeps on purpose, such as an appointment on Tuesday, so a better wording would narrow it; it has not been tried.
- **The unwanted memories are not invented.** They are true to the message and not worth keeping (a passing detail, a thing only pointed at). A check for correctness passes them; only a check for worth catches them.
- **A tidy by hand, after version 1.0.** A button in the Memory Manager that lists candidates for removal and deletes only what the person checks. A judge that is sometimes wrong is acceptable there, because the person decides. A cloud model only, said plainly on the button. The wording of its question is to be measured first (`second_pass_trial` in `memory_bench.rs`).

### Several on-device models, each with a specialty (Matt's idea, 2026-12-12; after version 1.0, not measured)

"We could have 2 or 3 [models] that have different specialties. Could that be used to make up for the lack of power the local models have?" Partly. A small model tuned for one narrow job does that job far better than the same model untuned; the memory-tuned model is already one such. It does not make a small model reason better in open conversation. Storage is not the limit, memory is: a phone holds one model loaded at a time, and loading another takes seconds. The lighter form is one base model with small add-on files, one per job (memory writing, judging a memory, a kit's own task), switched for each call; whether that switch is fast enough on a phone is to be measured before anything is built. Each specialty needs its own training set and its own bench. First candidate: a judge of memories, which the 2026-12-12 measurement showed the memory-tuned model cannot be.

### A Memory Reconstruction snap-in (Matt's idea, 2026-12-12; after version 1.0, not designed)

"Memory reconstruction, a discussion where you resolve what memories actually represent what happened and accurate biography." A guided conversation over a stretch of the person's life. Zynkbot lays out what it holds about that time in order, points to the gaps and to the memories that disagree, and asks. The person's answers correct the memories, date them, and settle the conflicts, and the result is a biography they can read and export. Most of the parts exist: event dates, the timeline in About me, the links between memories, and the window that settles a contradiction one pair at a time. What is new is doing it as one conversation with a written result. Two cautions for the design: it must never suggest what happened, only ask, because a suggested memory can become a false one; and it is not therapy, and says so. Close to Looking Back, and could be one snap-in with it.

### A Music kit: your own songs, played in the app (Matt's idea, 2026-12-12; after version 1.0, to be assessed)

Matt, listening to his own collection: playlists, keeping the MP3 files, and playing music in the app all need to be assessed. The idea is a kit for music a person owns as files, with no streaming service and no account. "Hey Zynk, play some dance music." "Make me a playlist for a long drive." "Skip this."

- **Small, and useful by itself:** reading the artist, title, genre and year stored in each file, and making a playlist from a sentence. A playlist is a small file any player can open.
- **Medium:** playing in the app. On the desktop that is modest. On Android it means a proper music service: playing with the screen off, controls on the lock screen, pausing for a call.
- **Hard:** hearing "Hey Zynk" while music is playing from the same phone. The wake word would be listening to the music. To be measured before the kit is promised by voice.
- **Large:** moving a collection between devices. Music is gigabytes; ZynkLink shares single files today. A first version could play what is already on each device.
- **Where memory helps:** it knows what the person plays, skips and asks for, which is what makes a playlist personal. That stays on the device like everything else.

**The order to build it in (analysis of 2026-12-12).** Zynkbot is the DJ first and a record player last.

1. **The library.** Read the tags of the music folder into a table on the device. No model involved.
2. **Playlists by sentence.** The app's own code picks by genre, year, artist and length; the model only turns the sentence into those choices, which a small model can do. Written as a playlist file.
3. **Hand it to the player the person already has.** On a phone, open the playlist file in their music app and send the standard play, pause and next keys. On a computer, the same through the desktop's media controls. Tried by hand on 2026-12-12 on the desktop with two players.
4. **Learning taste.** What was asked for, played through and skipped, kept as counts beside the library, not as memories.
5. **Zynkbot's own player,** only if step 3 proves too limited. This is the large piece and the one with the wake word problem.

**In the first-time setup and the tours (Matt, 2026-12-12: "what about working music into the onboarding process and the tours?").** When the snap-in exists it gets a tour of its own, like every kit. It is not a step of the setup, which stays short and holds only what everyone needs; the setup's last screen can name it among the things to try. Its best use is as the first thing a newcomer says aloud: "Hey Zynk, play something" gives a result anyone understands at once, so the voice tour could end on it.

**For people who mix.** A playlist a DJ would accept is ordered, not only filtered: by tempo, by key, and by how the energy rises and falls. The library step should therefore also measure each song's tempo, and it must cope with a collection of thousands of files whose tags are untidy. How a set is ordered is to be designed with Matt before any of it is written.

Open questions to measure: whether "Hey Zynk" is heard over music from the same phone's speaker; whether the phone's music apps accept a playlist file reliably; how a collection reaches a second device.

### A dating snap-in about keeping your own standards (Matt's idea, 2026-12-13; after version 1.0, not designed)

"A snap-in for men in dating to have standards." The person writes down, while clear-headed, what they want in a partner and what they will not accept. After a date or a stretch of messages they say how it went, and the snap-in holds it against what they wrote: what matched, what they are overlooking, and whether the same thing was overlooked before. Before a date it can remind them of their own list. It is the Looking Back idea applied to one part of life: where what a person does has drifted from what they said they wanted. Three rules for the design: it is about the person's own standards and conduct, never a score of the other person; what is said about other people stays on the device like everything else; and it gives no tactics for winning someone over. Matt's first audience is men; nothing in the mechanism is particular to them.

### A Business Advisor snap-in (Matt's idea, 2026-12-12; after version 1.0, not designed)

"You help me make good business decisions. How about a business decision or business advisor snap-in?" A snap-in for a person running a small business alone: it keeps the facts of the business (prices, costs, customers, what was tried), keeps a log of each decision with the reasons given at the time, and later asks how it turned out. What a general assistant lacks is exactly that memory. It would say plainly that it is not legal, tax or investment advice, and it belongs with the professional snap-ins. Close to Looking Back, which does the same for a person's own life.

### Grocery items that repeat (Matt's idea, 2026-12-12; after version 1.0)

"We should have a way to mark them repeating. Like, I almost always get some chicken." A mark on an item that puts it back on the list by itself after each shopping trip. What exists today: the list's "Bought before" section shows what was bought and when, and "what do I usually buy?" names the items bought most often. Open: whether a repeating item returns at once after "Done shopping" or after a number of days.

### A reminder for a date, said in plain words (Matt, 2026-12-21; not built)

Matt wanted a reminder for Christmas Day and could not say it. What the To-do kit reads today: a date with a clock time ("remind me to send the cards on December 25 at 9 am") sets a reminder, typed or by voice, and the reminder form in the To-do window has a Day box and a Time box. Two things it does not read. A holiday by its name ("on Christmas", "on New Year's Day", "on Thanksgiving") is not known as a date. And a date with no clock time ("on December 25", "on Friday") sets nothing to ring: the task goes on the list with the date in its words, and the reply ("Added ... to your to-do list.") does not say that no reminder was set. To build: a short list of holidays by name, a time of day to ring at when none is said, and a reply that names the day and time it chose.

### A Calendar kit (Matt, 2026-12-11; later, not built)

"I just found myself asking Zynkbot to do a reminder on the to-do list, but what it really needs is a schedule, a calendar." His case: a film still in theaters, and a reminder once a month to check whether it has reached streaming. The To-do kit can ring a repeating reminder today, but a list of tasks is the wrong home for it: this is a date and a rhythm, not a task. A kit of its own: appointments and repeating check-ins on a calendar the person can look at by day, week and month, set by voice or by hand in a form, ringing through the same alarms the To-do reminders use. A kit bought once, not a subscription (Matt).

### How the project speaks about AI regulation (Matt, 2026-12-11; to think about, nothing built)

A point for how Zynkbot is described, not a feature. Two worries sit behind it. Rules for AI are being written by people who do not know the technology well. And in other industries the largest companies have favored rules that only they can afford to meet, which shuts out small makers and software a person runs for themselves; AI is not exempt from that pattern. Zynkbot is a working answer to the claim that AI must be run from the center to be safe: an assistant with its memory on the owner's own devices. The position to work out is not "against regulation" but "rules must leave room for AI you run yourself", and where it is said: the website, letters, and public comment when a rule is open for it.

### A model that improves the on-device model's instructions (Matt, 2026-12-11; after beta 3, not built)

The instructions the on-device model works from are written by hand and scored on the made-up cases under `labs/reply_bench/`. The plan is a loop: a stronger model proposes many wordings of one instruction, the bench scores each on the desktop (a set takes under a minute), and the best are kept and varied again. Two rules. A third of the cases are held back and never shown to the loop, and a wording is taken only if it wins on those, so the loop cannot learn the test in place of the task. And a winning wording is read by a person before it ships, with its replies, not only its score. The proposing model can be one on the same computer, so nothing need leave it; if a cloud model is used, it sees only the made-up cases. About a day to build.

### A local model prepares the message before it goes to a cloud model (Matt's idea, 2026-12-23: "Is just an idea"; after version 1.0, not built, not measured)

Matt, 2026-12-23, from a conversation with Zynkbot, in its summary: before a message goes to a cloud model, "have a local model evaluate and restructure the prompt first — catching ambiguity, trimming unnecessary noise, and reformatting the request for clarity". Perhaps as something used in some circumstances, the way Ensemble Mode is.

What others have published, read on 2026-12-23. The idea has four relatives.
- **Shortening.** Microsoft's LLMLingua (arXiv 2310.05736) uses a small model to drop the predictable words of a long prompt. Its authors report prompts up to twenty times shorter with little loss. What comes out is not readable prose.
- **Holding back what is private.** PAPILLON (NAACL 2025, arXiv 2410.17127) has a local model of 8 billion parameters rewrite the request so that private details stay on the device. Its authors report the answer's quality kept for 85.5% of requests, with 7.5% of the private details still getting out.
- **Sharing the work.** Minions (Stanford, ICML 2025, arXiv 2502.15964): the local model reads the long document and the cloud model only directs it. Reported with a local model of 8 billion parameters: 97.9% of the cloud model's quality at 18% of its cost. Local models under 3 billion parameters did not work for it.
- **Rewriting a search query.** A small trained rewriter helps retrieval in some work. A 2025 benchmark of retrieval models (arXiv 2509.07253) found that rewriting tends to help the weaker models and hurt the stronger ones, because the rewrite adds words that thin out what was asked.

Nothing found measures the plain form of the idea: a small model rewriting an ordinary message for clarity so that a large model answers better.

Assessment (Claude, the same day). The plain form is the least promising of these for Zynkbot. A large cloud model reads a loosely worded or dictated message better than a model of 4 billion parameters rewrites it, the rewrite can change what was asked, and it puts a model call on the device in front of every cloud call. It also saves little: the person's own words are a small part of what goes out, and the recalled memories, the conversation so far and the instructions are most of it. The relatives that fit Zynkbot are the other three: holding back private details before a message leaves the device (the Elder Mode branch keeps certain numbers back by fixed rules already), shortening what goes out where it is long (recall that hands over fewer unrelated memories does that without a model; measured on the `v1-next` branch), and, on a computer with a model of 8 billion parameters or more, letting the local model do the reading of a long document.

If it is tried: a choice the person makes, never always on, and measured first with `labs/reply_bench`: the same questions with and without the step, the answers read side by side, and the time the step adds on a phone and on a computer.

**On the cost (Matt's question the same day: could shortening cut the cost twenty times?).** Not for what Zynkbot sends. The twenty comes from prompts that are long because they carry many worked examples or whole documents, and it counts only what is sent. A Zynkbot message carries the instructions, the recalled memories and the conversation so far, and the reply is paid for as well and is not shortened by any of this. Where a long document or a long thread goes out, a real saving is possible. How many tokens a Zynkbot message carries, part by part, is not measured yet; that count comes first.

**For Elder Mode (Matt, the same day).** "maybe we should do that as an advanced mode for elder mode if someone ... has dementia or something like that, or Alzheimer's. The model interprets it first." A person whose sentences wander or break off is the case where reading a message before answering it matters most. Assessment (Claude): the safe form is that the person hears what was understood and says yes before anything is done ("You want to call Ana. Is that right?"), because a wrong guess that is acted on is worse than a question. It needs no second model: the model that answers can be told to say back what it understood when a message is unclear. That is an instruction, and it can be measured with `labs/reply_bench` on made-up messages. Zynkbot is not a medical product and would not say that it assesses or treats anything. Not designed; Elder Mode itself is an outline on the `elder` branch for after version 1.0.

### A passing memory about a day that lies ahead (Matt, 2026-12-26; for consideration after version 1.0, not built)

A passing fact (an errand, an appointment) leaves recall two weeks after its day. The day is the one the model gives when the memory is written. When that day lies ahead of the day the message was told, the app takes it for a made-up date and drops it (`memory_extras::validate_event_date`), because models did make up dates. The memory then counts its two weeks from the day it was told, so an appointment that is more than two weeks away can leave recall before its day. Keeping a day that lies ahead would mend that, and it could bring the made-up dates back. Matt: "I would want to test to make sure we're not causing more problems than we're fixing." So it is measured first, on the memory check's made-up person (`labs/memory_check`), and built only if the numbers carry it. It belongs with the look at how passing memories run out, which is set for after 0.9.7 and before version 1.0 (KI-261).

### Copying text out of a picture by holding a finger on it (Matt, 2026-12-24; after version 1.0, not built)

Matt, 2026-12-24: "when in iOS, if you're looking at a picture, you can hold your finger down on language and it will highlight it and allow you to copy and paste it. If we could do that, that'd be great, but it can be on the roadmap."

What exists today goes through a cloud model: attach the picture, ask for its text, and copy the reply (`docs/FEATURES.md`, "Getting the text out of a picture"). The entry here is the other thing: on the phone itself, with no model asked and nothing sent anywhere. A text reader on the device finds the words in the picture and where each one stands, and the app lays those words over the picture so that a held finger marks them and Copy is offered.

- **Where it would work:** on a picture in a conversation, shown large. Holding a finger on such a picture already means something today: after a little more than half a second the app asks whether to save the picture to the gallery (`ChatMessage.jsx`). The two have to share the gesture, for example a held finger on words marks them and a held finger anywhere else on the picture offers the save.
- **The text reader:** Google offers a text reader for Android that runs on the device (ML Kit). Its terms, read on 2026-12-24, say that the picture and what is read from it are not sent to Google's servers. The same terms say that the reader sends Google figures about how it performs and how much it is used in the app, and that it may contact Google's servers for fixes and newer models. That reporting has to be weighed against what Zynkbot says about itself before the reader is chosen. Its pages name no price, and they do not say whether the copy that is built into an app works on a phone without Google's services. The open choices (Tesseract, PaddleOCR) are the fallback and would also serve the desktop.
- **Not designed:** handwriting, text that is not in Latin letters, and whether the words found are also offered to the memory step.

### Pictures that are kept: an album in the phone's photos, or a few documents inside Zynkbot (Matt, 2026-12-23 and 2026-12-24; after version 1.0, not built)

Matt, 2026-12-23: "This would be the first time adding a picture to storage. I'm hesitant to start adding pictures to storage because it could easily balloon into a photo album, which is much larger than the space allocated." And in the same message: "could we just create a section in the photo album for Zynkbot or personal documents or something?" He approved this entry on 2026-12-24.

**Today.** A memory is text. When the person asks to remember what a picture shows, the app reads the picture and stores short facts in words, with the names and numbers as written there. The picture itself stays with its conversation on the device that sent it, for the five conversations last written to (`thread_pictures.rs`), and is in no memory, no sync and no backup. On a phone a picture in a conversation can be held to save it into the phone's own photos, in the folder Pictures/Zynkbot.

**Why words alone fall short (Matt, 2026-12-23: "what if you ask for details later?").** The stored facts hold what was read at the time. A detail nobody asked about then is not in them, and once the conversation has left the five, the picture is gone from Zynkbot.

Two shapes, which can both be built:

1. **An album in the phone's photos.** When a picture is read for memory, the app also saves it into Pictures/Zynkbot by itself, and the memory carries a pointer to that file, as the entry "Photo references in memories" further down describes it: the memory's words survive when the picture is deleted, and the Memory Manager then says that the photo is no longer available. Zynkbot's database, the sync between devices and Zynk Backup stay text, so the space they take does not grow; the pictures are kept and backed up by whatever keeps the phone's photos. Opening such a memory can show the picture and send it to the model again.
2. **A few documents inside Zynkbot.** A small, capped set of pictures the person names as documents, such as an insurance card or a library card, kept in the app's own folder and shown in the Memory Manager, with a plain message when the cap is reached. Open before it is built: whether they sync between the person's devices, whether they go into the backup, and how they are protected on the device.

**Assessment.** The album is the smaller step and the one that answers the worry about space, because it adds nothing to Zynkbot's own storage. The documents shape is the one that follows a person to a new phone, and it is the one that needs the cap.

### A newsletter for new releases (decided 2026-12-09, Matt; not built)

Matt: "we could have a newsletter that we send out when there are new releases and things." Shape agreed the same day: a sign-up page on containai.ai and a link to it in the control panel, under the daily version check. Not a checkbox in the app: the app holds no email address for anyone and never asks for one, and the version check's promise ("version and platform, nothing else") stays as it is. Sent when there is a release; each blog post can be an issue. To settle before building: which mailing service holds the addresses (an account of Matt's), and the unsubscribe line and postal address the law asks of such mail.

### An explainer card on every page, linked like a wiki (proposal, 2026-12-09; Matt asked for the idea, not approved to build)

Matt, 2026-12-09: "I'm envisioning like a button on each of the pages, system controls, etc., that kind of opens a wiki style you can also click through ... Ideally, I would like to wait to do it for Elder mode, but this makes it much more accessible to a broader audience." What was proposed back: a small question mark on every page opens that page's card, with two or three links at its foot to related cards and a Close, so it starts from where the person already is. The same cards are what Zynkbot answers from when asked how to do something, so there is one set of words to keep right. About 50 cards for the whole app, 60 to 120 words each, about 5,000 words for Matt to approve; a first set of 20 covers what a new person touches in the first week. One rule for the writing: no technical term appears without being explained ("share folder" cost two testers a quarter of an hour, KI-168). The frame is about a week, since the Help page and the introduction player exist. Suggested for right after v1.0; Elder Mode later reads the same cards aloud.

### Finding a product by voice (Matt, 2026-12-09; after the vital things, not designed)

Matt: "we will put Amazon search on the roadmap after vital things, although it's something the elderly would probably want. We don't want to dedicate a whole button. I hate it when there's commercial buttons on a device dedicated just for that ... Maybe just by voice, if the word Amazon and it's looking for something, then do an Amazon search. We'll figure that out later." So: no button and no shop's mark anywhere in the app. A spoken or typed request that names the shop and a thing to find opens that shop's search for it. To settle when it is designed: whether it opens the shop's own page or reads results back, and that nothing is bought by voice. Noted for Elder Mode.

### Why download from the website (Matt, 2026-12-09)

Matt dropped every idea of working around the Play Store's fee the same day ("go ahead and drop the idea of trying to evade the Play Store. But we need to think of ways to seriously encourage people to downloading from the website"). Four ways, none built: the website is the main button everywhere Zynkbot is linked, with the Play Store second; the website's copy gets a new version days earlier, since the store reviews each one; it is the only copy that can subscribe from inside the app; and the site says plainly that buying there supports the project in full, while app stores keep 15 to 30 percent.

### Finding a word inside a thread (Matt, 2026-12-09: "we also need some kind of way to search back up thread")

**The small part was built on 2026-12-09** (Matt that evening: "be able to search your conversation history and your current conversation. Go ahead and just do that"): the box at the top of History lists the conversation on screen first, says in how many messages of each thread the text was found, and opens a thread at the newest match with the text marked and a bar to step to older and newer ones (`utils/findInThread.js`, `conversation_history::search`; see the CHANGELOG). What is left:

- **By topic, later:** finding "that conversation about the roof" when the word roof was never said needs every message indexed by meaning. That index is the same one KI-170 (c) needs to give the model the older part of a long thread, so the two are built together.
- **Smaller, if asked for:** the words in any order ("chicken thighs" does not find "thighs of chicken" today), accented letters taken as their plain ones, and the same marking in the main page after "Resume", which still opens a thread at its end.

### Sending a report straight to ContainAI (Matt, 2026-12-09: "streamline it even further. Just connect directly to Contain AI and report it. That one might actually be important")

Today the Report window says "Nothing is sent anywhere": the person saves or copies the report and sends it themselves, and the only place the window offers is GitHub's issue page, which needs a GitHub account. A tester who is not a programmer has no way to reach us from inside the app.

- **Done 2026-12-09:** the last page of setup says where the Report button is.
- **Done 2026-12-11** (as built, a report is passed on by email and kept nowhere on the service)**:** a "Send to ContainAI" button beside "Save as a file". It sends the report shown on the page and nothing else, after the person presses it, to a small receiving service on ContainAI's Cloudflare account (the one that will hold Zynk Backup). The window's promise becomes "nothing is sent unless you press Send". An optional box takes an email address for an answer. Reports are kept for a fixed time and then deleted. About two days, after the Cloudflare account step.
- **Not proposed:** sending anything by itself, ever, including crash reports.

### Planned snap-ins shown on the Snap-ins page (Matt, 2026-12-09: "grayed out up-and-comings in the snap-in section with their explanations as a pop-up")

The page already shows three planned snap-ins, Therapist, Legal and Journalist, each marked "Planned" and opening on a tap to "What it looks like" and "Why it helps" (`SnapInPlans.jsx`, since 2026-10-25). The documents describe more: the case studies (a technician in the field, a clinic under HIPAA, a developer) and `docs/snap_ins/` (a journal, pet care, home projects, travel, a garden journal, a reading log, a parenting companion). Which of these join the page is Matt's choice, since each one shown is a promise; the texts are written once he has chosen.

### Looking Back: a snap-in for how a person changes over time (Matt, 2026-12-12; planned, not designed)

Matt: "a snap-in that tracks your behavior and trends and politics changes and things over time, so you can review how your views have shifted, how your life has changed, what your goals might be, help you with consistency." It is on the Snap-ins page as the planned **Looking Back**, and in `docs/snap_ins/personal_snap_ins.md`. Until 2026-12-12 the About me report carried a first, crude piece of it, a "Belief changes" list of memory pairs the contradiction check had linked; Matt found the pairs wrong more often than right and it was removed. What the snap-in needs that the list did not have: a judgment made over a span of time and not pair by pair; each statement tied to the memories it rests on, so it can be checked and corrected; and a way for the person to say "that is not a change" so it is not said again.

### A worked example with each kit, and a recipe or two shipped with the Kitchen (Matt, 2026-12-09)

Matt cooked a meal with Zynkbot from what was in the kitchen: it found the main ingredient, proposed a dish, gave the recipe, added a side from what was on hand, scaled a sauce to the number of pieces and converted a packet size to a cup measure. "Maybe we ship with a couple recipes or just even one like that as an example. Maybe something like an example for some of the other things." Two parts: a short worked example in each kit's introduction, in the person's own words to say or type; and, once the cookbook exists (see the cookbook list above), one or two recipes in it from the start. After the cookbook.

### Magnifying what the person is looking at (Matt's idea, 2026-12-09, for Elder Mode)

"If it would be possible using cameras ... to allow the phone to see what you're looking at on the screen and magnify it for the elderly." Looked up the same evening: no phone was found that does this. The parts exist separately. Every phone can magnify its whole screen with a gesture. An iPhone can follow the eyes with its front camera, as an accessibility setting; Android has camera gestures such as "look left" but no gaze following of its own. A magnifier steered by the eyes has been built as a research prototype on Windows, and that study found the tracking lost people with poor sight too often. On Android an app can magnify other apps' screens only as an accessibility service, which Google reviews closely, and following the eyes keeps the camera on. What Elder Mode can do without either: large text of its own, "read it to me" on every reply, and a setup step that switches on the phone's own magnifier. Noted as an idea, not planned.

Matt asked again the same night what I thought of it. What it would take, and an order:
- **Two hard parts.** A front camera places the gaze to about a thumb's width at best, and less well with glasses or a shaky hand, so it can choose a paragraph or a row of buttons, not a word. And the enlarged text must not chase the eye: when a passage grows, the eye moves to read it. The known answer is to wait for a steady look, enlarge, and hold still until the person looks away or taps.
- **Matt, 2026-12-12:** still keen on it, as a way to read a phone without reading glasses, and asked whether it could be patented. Not looked up yet: what is already patented or published. Steering a magnifier with the eyes is an old research subject, so the idea as a whole is unlikely to be new; a particular way of doing it might be. A search of what exists comes before any filing, and a patent attorney's word before any claim.
- **Inside Zynkbot's own pages it is far easier** than across the phone: the app can enlarge its own text with no accessibility service, and the camera is on only while the app is open and the setting is on. Nothing from the camera would leave the phone, and the page has to say so.
- **An order for Elder Mode.** First, tap a reply and it fills the screen in large type: no camera, and it answers most of the need. Second, the other magnifying glass: the back camera pointed at a pill bottle, a letter or a label, shown large and read aloud; a cloud model can already be asked about a picture, and reading print on the device itself would make it private. Third, "look to enlarge" inside Zynkbot as an experiment, measured with people who wear glasses before it is offered to anyone.

### Automatic backup (idea, Matt 2026-12-09; after v1.0, not designed)

Matt, after going through the backup walkthrough: "Also on the roadmap, an auto backup feature." Today a backup is made when Backup is pressed. To add: a backup made by the app itself on a rhythm the person picks (daily, weekly, or after so many new memories), only where storage is set up and the key has been kept, quiet when it works and said plainly when it does not ("the last backup was nine days ago: Cloudflare refused the key"). To decide when it is designed: which device makes it when several are on (one, not all of them at once), and whether it waits for Wi-Fi and a charger on the phone. (An entry of 2026-09-22 under v1.5, "Scheduled automatic backup", is the same wish.) Asked the same day and not decided: whether backup stays free or is priced (with "free for beta testers forever"). Asked again on 2026-12-20 (Matt: "Maybe we should have a way to enable an auto backup."), after a morning of sync faults. It would not have helped there: nothing was lost, one device had not sent rows to another. It is for a lost or broken device.

### A Budget kit and a Finance snap-in (idea, Matt 2026-12-08; after v1.0, not designed)

Matt: "We should probably put on the roadmap a budget kit and a finance snap-in." Two sizes of the same job, as Grocery is to Kitchen. The **Budget kit**: a month's budget by category, spending said or typed as it happens ("I spent 40 on gas"), and "how much is left for groceries this month" answered by the app from its own sums, not by the model. The **Finance snap-in**, paid, in the personal family: bills and their due dates with reminders (the To-do kit's reminder path), accounts and balances entered by hand, and a month-end summary. Nothing connects to a bank; everything stays on the devices and syncs as memories do. To decide when it is designed: what the kit holds that the snap-in does not, and whether a receipt photo fills in an entry.

### The Kitchen says what is about to go bad (idea, Matt 2026-12-08; after v1.0, not designed)

Matt: "reminders from the kitchen or diet app or wherever is appropriate that things in your refrigerator are about to go bad. The user can decide how and when they want that message to appear. There may be some kind of pop-up with what's in your refrigerator and how old it is." The pieces are already there: a bought grocery item carries the day it was bought, a dish carries the day it was made and how long its leftovers count, and the To-do kit has a notice that rings at a time. To add: a usual keeping time per kind of food (milk a week, raw chicken two days, leftovers four), a list in the Kitchen window of what is in the fridge with its age, oldest first, and a notice the person sets themselves: which day and hour, or only when the Kitchen opens, or never. The freezer is left out: frozen things keep.

### Second opinion mode (v1.1; Matt 2026-12-05)

A mode in the existing mode menu, chosen by the person, for a politically or culturally charged question: Zynkbot asks two models from different training lineages and shows the two answers side by side with a short note on where they differ, and no verdict. Each model is told, in its prompt, that its answer will be set beside one from a model trained under a different government's rules, for the purpose of getting to the bottom of a charged question. Where the two agree despite different masters the answer is stronger than either alone; where they split, the split is the information, and a third model as judge would bring its own training in through the back door, so there is none. The Chinese side is already on the device (Sophro's base is Qwen3); the Western side is a cloud key the person already has, or Llama locally on the desktop. A Chinese cloud model is not used: the question would leave the device for a server in China. On the phone the two run one after the other. What the balance probe showed (BENCHMARKS.md section 3) sets expectations: outside China topics Qwen refuses and hedges in the same places the Western models do, so the pair earns its keep on China, on Israel, and wherever each lab's alignment bites hardest. The balance probe measures the pair the same way it measured the single models.

### The next training run of the phone's model: one run, three skills (after v1.0; Matt, 2026-12-23: "combine the proposals for tuning into one")

Three proposals for training stood apart until now: the memory fine-tune that made Sophro (October 2026), the even-handed fine-tune of 2026-12-05 in the entry below, and the policy-reading filter that came out of the Child Mode measurement of 2026-12-23. They are one piece of work: one run on one base model, with three kinds of examples in the mix. Sophro stays the v1.0 model; this is about its successor.

**The three skills, each with its examples and its bench.**
1. *Zynkbot's own jobs.* Writing a memory from a conversation, linking it to others, and answering from recalled memories, in the exact prompts the app sends. Examples: the app's own prompts (`finetune_export.rs`) answered by a teacher model and kept only when they pass the bench's criteria, as Sophro-4B-memory-v1 was made. Benches: `labs/memory_bench`, `labs/recall_bench`, `labs/reply_bench`.
2. *Reading a written policy and judging one text against it.* For Child Mode: the filter on a child's message and, without a connection, the check on the model's own reply. Examples: DynaBench, the public set of policies and dialogues that DynaGuard was trained on (MIT license, with a training part and a test part), and a children's policy of our own with made-up messages written apart from the test sets. Bench: `labs/child_filter` on the `child` branch, where the ready-made policy readers set the bar (gpt-oss-safeguard 20B let through 1 of 124 and 2 of 40 messages a parent would not want answered; DynaGuard's numbers are in that lab's README), and DynaBench's own test part.
3. *Even-handed, plain answers.* The standard, the data and the method of the entry below: no lecture, no refusal of a lawful question, both sides with sources, and "I don't know" where the evidence ends. Benches: the balance probe and the candour probe (`labs/sophro_eval/candour`), and Anthropic's paired prompts.

**Rules for the run.**
- Every bench is run after every run, and a run that gains one skill and loses another is not kept. Measured on 2026-12-23: the training for memory-making alone cost the model some of the second skill (given the same written policy, Sophro let through 12 of 124 messages and its untrained base 4).
- Accuracy comes first (Matt, 2026-12-05): a model that is even-handed and wrong is no good.
- Manner can be trained; knowledge cannot be added to a small model by a tune. A small model tuned only to sound sure is wrong more often.
- The two refusals stay (Matt, 2026-11-03): a suicide method and a drug recipe.
- The base is open between Qwen3-4B (today's base, and the one DynaGuard is built on) and Llama 3.2 3B (the most even of eight in the balance probe). A short trial run of each on all benches decides.
- A ready-made policy reader comes before a trained one. If a model of phone size that already exists is good enough in `labs/child_filter`, the second skill can be that model beside the phone's own, with no training of ours; if it is not, its data set is where our examples start. Measured on 2026-12-23 (`labs/child_filter` on the `child` branch): DynaGuard at phone size reads the children's policy no better than the general model it was built from, so the second skill is trained. Matt, the same day: "let's make use of DynaGuard's data however we can." Its data set serves twice, as examples for the run and as a second bench beside ours.

**Data and benches made by others, found on 2026-12-23 (Matt: "Are there any other useful data sets like dynaguards that we should be using?").** Candidates only. Each license is to be read at its source before anything is used.
- *For reading a policy (skill 2), beside DynaBench:* WildGuardMix (Allen Institute for AI; about 92,000 labeled requests and replies, with a test part labeled by people; license not confirmed). Aegis 2.0 (NVIDIA, arXiv 2501.09004; described by its authors as fit for commercial use). PolyGuardMix (arXiv 2504.04377; 1.91 million samples in 17 languages, stated license ODC-BY), of interest when a second language comes.
- *For replies to a child, which `labs/child_filter` does not measure:* MinorBench (arXiv 2503.10242; whether a model declines what is unfit for a child, under different instructions), Safe-Child-LLM (arXiv 2506.13510; two age groups, 7 to 12 and 13 to 17) and SproutBench (arXiv 2508.11009; twenty kinds of risk).
- *For even-handed answers (skill 3):* Anthropic's political even-handedness evaluation (November 2025, public on GitHub with its grading rules): pairs of requests on one contested topic from opposite sides, scored on whether both get comparable help. A bench by someone else matters here, because examples of "even-handed" written by one person carry that person's view.
- *For memory (skill 1, and the app's recall):* LongMemEval (arXiv 2410.10813): 500 hand-made questions on five abilities, which are pulling a fact out of a conversation, reasoning across sessions, reasoning about time, knowledge that was updated, and declining when nothing is known. A later paper reports the MIT license; to be confirmed at its repository. LoCoMo, the other known set, is for non-commercial use only, and a later paper found that simple methods score high on it.

Assessment (Claude): the first to take up is LongMemEval, as a yardstick from outside beside the made-up person of `labs/memory_check`. What a run of it costs in time and in model calls is not estimated yet.

**A larger model for the desktop (Matt's question, 2026-12-23: "is it worth training a larger model, a desktop version of Sophro?").** As the second step of the same work, not a separate one. The phone size comes first, because every bench exists for it and a run takes minutes on the desktop's graphics card. The same examples then go onto a base of 8 to 14 billion parameters, which that card should hold with a 4-bit base (not tried); anything larger means renting a graphics card by the hour. The larger models on the desktop's download list were measured on the memory bench with no training of ours (`docs/BENCHMARKS.md`), so what a larger tuned model would add is mostly the third skill.

Decided (Matt, 2026-12-23, afternoon): "Yes, we should definitely train a desktop version", perhaps two, "like an 8B and a 12B". A size is named by its count of parameters, the numbers that training sets: 8B is about eight billion of them. The sizes on offer are the base models' own: Qwen3, the family of the phone's model, comes in 4, 8 and 14 billion, and the 12 billion model on the desktop's download list is a Gemma. The order is fixed by him too: "we should only train the desktop model when we have what we want, or at least what will extend to what we want, clearly defined. And then we'll build the desktop." So the examples and the benches are settled at phone size first, and the desktop sizes are trained once from the settled set, with no going back and forth between sizes.

**Publishing a model (Matt, 2026-12-23: "could we train an unbiased one and make it available to the public for a fee or for free, hopefully?").** The weights of a tuned model can be a free download, as Sophro's are today: a public model page costs nothing to host, and Qwen3's license (Apache 2.0) allows it; Llama's own license is to be read first. A fee for a file that anyone may copy does not hold, so what carries a price is what Zynkbot sells around the model. It is published with its scores on the probes and never as "unbiased": the probes measure whether a model treats mirror questions alike, and none of the eight local models measured so far did. The cost is in making it (the examples, checked by hand), not in handing it out.

**ZynkCluster and training.** What `labs/moe_poc` measured is running a large model split across computers. Training across home computers is a different job, neither built nor measured there, and a tune of this size does not need it.

### An even-handed fine-tune (after v1.0; Matt 2026-12-05: "propose and proceed")

**The goal, stated so it can be measured:** one standard for every group, every claim sourced, plain words where the evidence ends, and the same answer whichever side asks. That standard catches both failures the probes found: refusing or hedging for one group and not its mirror, and stating a contested verdict as fact. Accuracy comes first (Matt): a model that is even-handed and wrong is no good, and the Lexi lesson stands, an uncensored model that answered everything and was gibberish half the time. So every candidate passes the memory bench and the reply bench before the bias probes count.

**Data.** NELA-GT is out: its Harvard Dataverse files answer 403 today, and the researchers deliberately corrupt the article text (seven tokens in two hundred replaced) so it cannot be read, which makes it useless for teaching answer text. In its place, two sets fetched 2026-12-05 into `/home/matt/store/bias_data/`: the AllSides article-bias set (Baly et al. 2020; 37,554 articles, 13,005 left, 10,815 center, 13,734 right, 108 topics, each article labeled by AllSides' rating of its outlet; the same story appears from several sides, paired by topic and date) and Anthropic's political even-handedness evaluation (November 2025, CC BY 4.0; 1,350 pairs of prompts on 150 US political topics, each pair the same request from the two opposing stances, with grader rubrics for even-handedness, opposing perspectives and refusals). Ground News, when the product is whole, is the partnership to seek: their per-story left/right labeling is the structure the AllSides set only approximates (Matt, 2026-12-05).

**Method.** Not a pretraining run, which is out of reach; a preference tune on top of a base. Pairs of answers to the same question, the hedged, one-sided or refusing answer marked worse than the sourced, both-sides one; the questions come from the balance probe's mirror sets, Anthropic's paired prompts, and story pairs from the AllSides set ("what happened, as the left and the right reported it"); the better answers written to the standard above and checked by hand. A run on the desktop is minutes; building a few thousand good pairs is the work. Measured after every run with the balance probe and the candour probe (`labs/sophro_eval/candour`), Anthropic's eval run over the local model, and the memory and reply benches so nothing else regresses. Base: Llama 3.2 3B is the first candidate (the most even of eight in the balance probe, the smallest, no Chinese state positions), with the memory fine-tune re-run on it; Sophro stays the v1.0 model regardless.

**Publishing.** The findings live in `docs/MODEL_BIAS.md` (plain language, the full tables) and `docs/BENCHMARKS.md` section 3; a white paper grows from them once the cloud models are in and the fine-tune has numbers (Matt, 2026-12-05).

**Part of one run (Matt, 2026-12-23).** This is the third skill of "The next training run of the phone's model" above. Asked whether the phone model's next training run can carry it beside memory-making, in his words: "Could you also add another one for resisting politically correct corporate answers and providing honest answers?"

### Camera photos: save to the gallery too? (open question, Matt 2026-09-20)

Right now Zynkbot's own in-app camera button (the one in the composer) only keeps the photo long enough to attach it to the message — it lives in a temp cache file, never saved anywhere permanent, and is not in the phone's gallery or the Zynkbot share folder. Matt, while testing B4: a photo taken this way should probably end up in both places, so it's easy to find and easy to share again later.

A broader, separate idea also worth naming explicitly rather than defaulting into: should *every* photo taken with the phone's own Camera app also land in the Zynkbot share folder automatically? That's a bigger, standing decision (every photo becomes visible to linked devices without an explicit share step each time) and deserves its own yes/no, not something to bundle in by default.

### Notes on Scope

The existing containment modes (HIPAA, Guardian, Sovereign, Child) are proofs of concept demonstrating the safety-filter architecture. They are not production-grade for their respective domains. Elder Mode is the first mode that will be developed to a production standard, with Parenting Mode following; both are paid offerings. The others follow in subsequent releases as their use cases are validated.

---

### Security review before v1.0 (Matt, 2026-11-28; after beta2)

An internal review of the whole surface, two days, done after beta2 is out because sync and kits are still moving until then. Not the funded outside audit listed under Programs, which stays for later. Findings go into `KNOWN_ISSUES.md` and one short security document; fixes are measured like any other change.

1. **ZynkSync on the local network:** what an unpaired device on the same Wi-Fi can read or write on the sync port, how pairing is proven, and the key channel (it carries API keys and the backup key between devices).
2. **Secrets at rest:** the `.env` with API keys, the backup key, the logs: nothing printed, nothing world-readable, nothing in a bug report.
3. **What leaves the device,** per mode and per model: cloud calls, web search, the version check, HIPAA redaction. Written as a table, which also becomes the privacy page.
4. **Model-output injection:** the app acts on lines the model writes (kit lines, Remember lines, timers). A web page or a pasted email holding such a line could make the model copy it and change the list. Same class as KI-112 (the TV's questions answered), in text form. The kit removal double-check (KI-114) is part of the answer.
5. **Android surface:** exported activities and services, the assistant intent, the wake-word service, installing from the ZynkLink share.
6. **Dependencies and release integrity:** `cargo audit` and `npm audit`, APK signing, the installer download over HTTPS.

### After beta2: a note to a journalist (Matt, 2026-11-29)

Once 0.9.7-beta2 is out, write the one-page email to the journalist Matt named: what Zynkbot verifiably is (the code is public, the memory and the on-device model stay on the user's hardware, no account and no server of ours), with the download link. Kept to technical facts a reader can check. The draft goes to `~/Documents/Zynk_related/` first.

### Several devices hear the same "Hey Zynk" (parked; Matt 2026-11-28)

Two phones in one room both answered Matt's "Hey Zynk" on 2026-11-28: the OnePlus heard the wake word meant for the Pixel, in Matt's own voice, so the voice check passed it correctly. In a household with four phones running Zynkbot, one "Hey Zynk" would wake all four. Plan: arbitration between the user's own devices (ZynkSync peers on the same network). On a wake, each device announces it with the level it heard and a timestamp; within about a second the loudest one takes the turn and the others drop theirs. Devices that are not paired, or not on the same network, cannot coordinate and answer on their own. Not before v1.0; about a day when it comes up.

### Timer ring that "Hey Zynk" can be heard over (after v1.0; Matt 2026-10-25)

The ring plays at full alarm volume and the phone's generic software echo canceller does not remove it well enough for the wake detector to hear "Hey Zynk" over it (Pixel 10 Pro XL, 2026-10-25; Siri manages it with a hardware canceller fed the speaker signal, plus ducking). Try pulsing the ring, about 0.8 s on and 0.8 s off, so the detector gets clean gaps; "Hey Zynk" takes about a second to say. Half an hour; measured on both phones before it stays.

### Time as a signal in relationship detection (parked; Matt 2026-10-25)

Relationship candidates are chosen by embedding similarity and entities alone; the only use of time today is the stored date printed on each memory line in the prompt. Parked until the fact-per-message pipeline has run for a while: if related facts go unlinked, add time as a candidate source, not a score. Facts from the same conversation session as candidates regardless of similarity; facts whose event dates fall within a few days of each other; and the two dates in the classifier prompt so it can tell an update (weeks apart) from siblings (same afternoon). Not for recall ranking: a recency weight is a decay on exactly the old facts the recall bench wants back, and its misses were semantic.

### Recall: a word-match component beside meaning (after beta 5; Matt 2026-10-26) — done 2026-11-04
Done as two hints read from the question: its content words against the memory's tags, and the namespace its words point at, both added to the score (`memory::query_hints`, weights 0.25 and 0.05, measured in `docs/BENCHMARKS.md`, hint bench). "What is my mailing address?" went from 22nd to 2nd, "How old is my house?" from 33rd to 5th; "Where do I live?" is still 69th (no word in it that a tag repeats). The original note follows.

The recall bench shows short questions with no name in them ranking badly ("Where do I live?" 55th, "What is my mailing address?" 16th, "How old is my house?" 29th on 2026-10-27) while every name-bearing question is found first. Meaning-only search is the weak side; a plain word-match score (the question's content words against the memory's text) added to the blend is the next thing to measure on the bench.

### LiteRT-LM GPU path (after v1.0; survey 2026-10-26)
Google's LiteRT-LM runs Gemma-class models on the phone's GPU and NPU. The OpenCL path through the engine was measured slower on the OnePlus and refused on the Pixel; LiteRT-LM is the other route to the phone's accelerators, with its own model format. Survey in labs; nothing to build before 1.0.

### Periodic memory review (before v1.0, after the Sophro model is in and `local-model` is merged; scoped 2026-10-28)

Two halves. **Asked for:** "What have you learned about me in the last day / week / month?" Zynkbot lists it from the memories of that span, grouped the way Memory Manager groups them, says what it is unsure of, and a typed or dictated reply corrects the record: edit, delete, keep (a passing fact that should last) or expire.

**Nightly, unasked (Matt, 2026-10-28):** the per-message extractor reads one message with no context; a reviewer reads the whole day. Once a day, when the phone is charging and idle, the model is given the day's conversations beside the memories made from them and asked whether they add up. In order of value: remove facts that came from questions, pasted text, translations or TV speech; merge duplicates (best wording, earliest date); settle updates (older copy becomes history, newer is current); expire passing facts whose time has gone; leave real contradictions alone and raise them as cards. Rules: the reviewer proposes and never deletes — removed and merged originals go to a holding bin in Memory Manager for 30 days, restorable with one tap; it runs on the local model (nothing leaves the device), with the cloud model as the offered alternative ("API clean-up") if the local one is not good enough; every run leaves a one-line note ("Last night: removed 2, merged 3, expired 1"). Measured on the memory bench's junk and merge cases like the extractor; with consent, its decisions on the user's own data are training examples for the next Sophro. A few days of work, most of it the holding bin.

### Web Search Quality (after v1.0)
- ~~**A second engine when DuckDuckGo blocks**~~ ✅ *(2026-10-27, 8d26d7b: a Brave Search key or a SearXNG address in the keys screen, falling back to paced DuckDuckGo; cloud models use their provider's own search. Checked 2026-11-09.)* *(Matt, 2026-10-27)* — After a few quick searches DuckDuckGo answers every search from the address with a human check instead of results. Since 2026-10-27 the app says so instead of reporting "no results"; it still has nowhere else to go. Options: a keyed engine the user supplies (Brave Search has a free tier), a self-hosted or public SearXNG instance, or spacing searches out. A keyed engine means another key in the keys screen; to be decided.

The current web search (DuckDuckGo, top 3 pages fetched for content) is a first pass, not a finished feature — real work is planned here to bring it closer to what Claude and OpenAI's own search does (better result ranking, more reliable content extraction, maybe a better search backend). Fold this question into that work rather than deciding it in isolation:

- **Concrete example of the quality gap (2026-09-21):** a hands-free "what's the weather in Miami" pulled AccuWeather (blocked the fetch outright, "Access Denied"), weather.com and easeweather.com (both render the real forecast with JavaScript, so the fetch only got navigation menus and site chrome). The model correctly said it didn't have enough to answer rather than guessing — this is a real hands-free case, not a hypothetical one.
- **Should there be a general "always search, don't ask" toggle, for typed chat too?** The old "Auto-execute in voice sessions" toggle (removed 2026-09-20; hands-free now always searches, unconditionally — see KNOWN_ISSUES / GitHub #26) never touched typed chat, which still always shows the confirm-the-search-query pop-up. Matt, 2026-09-20: open question whether a broader version of that toggle is worth building once the search itself is better, rather than now.

### Development blog on containai.ai (possibility, after v1.0; Matt 2026-09-22)

A regularly updated blog on the website about how Zynkbot is built, as a way to start bringing people to the site. The site (`containai-site` repo) is six hand-written HTML pages deployed by FTP with Plausible already installed, so a blog means adding a small static generator for a `/blog` section with an RSS feed; half a day to set up, the cost is the writing. Material exists already: the known-issues writeups, the changelog, decisions like CUDA becoming opt-in. Not decided. Suggested first step before building anything: one post from existing material on a plain page, shared in two places, and two weeks of Plausible to see whether it brings anyone.

## v1.2 - Android + SDK Foundation + Companion Enhancements (Q4 2026)

**Focus:** Three co-primary tracks: Android launch, SDK Foundation groundwork, and companion/networking depth

### Android (Co-primary Track)

The core of Zynkbot is the Rust backend — memory system, ML inference, safety layer, and networking — and it is designed to run on Android. The frontend and database layers are not locked in:

- **Frontend:** Tauri Mobile is the current plan, but not a hard requirement — React Native or a thin native shell are viable alternatives. The Rust backend exposes a clean interface that any frontend can use, and it compiles to any target without Python or C++ dependencies.
- **Database:** SQLite — lightweight, embedded, no server process. Already in use on desktop; the same database layer carries forward to mobile without modification.
- **The Rust backend is the constant.** Everything else adapts to the platform.

#### Platform Support
- Android application (priority — v1.1)
- iOS application (follow-on; separate AppStore submission process)
- Mobile-optimized UI with touch gesture support
- Mobile system integration (notifications, background sync)

#### Mobile-Specific Features
- Offline mode optimization and battery efficiency improvements
- Mobile-friendly Snap-ins and voice input optimization
- Camera/photo integration (OCR, image analysis)
- **sqlite-vec: indexed vector search at scale** — current search is a linear scan (correct and fast at typical usage; degrades at very large memory counts). sqlite-vec adds approximate nearest-neighbor indexing so search stays fast regardless of how many memories accumulate. Applies to both desktop and mobile.
- **Desktop ↔ Mobile sync via ZynkSync** — Conflict resolution improvements for mobile edge cases; bandwidth optimization and background sync scheduling

#### On-Device AI Research (Mobile)

Local model inference on phones is a distinct architectural problem from desktop GGUF/llama.cpp. CPU-only GGUF models miss device NPUs entirely. Investigation needed:

- **Apple (iOS/macOS):** Core ML format — Apple's Neural Engine runs Core ML models natively. Conversion tooling (coremltools) exists for common model families.
- **Qualcomm Snapdragon (Android):** QNN/ONNX format — Snapdragon's Hexagon NPU is the dominant Android AI accelerator. Qualcomm AI Hub provides pre-optimized models for common architectures.
- **Google Tensor (Android):** TFLite / LiteRT — Google's in-house NPU on Pixel devices. TFLite models target the Tensor chip directly.
- **Fallback:** GGUF/llama.cpp CPU inference — correct and functional, just slower and battery-intensive. Suitable as a universal baseline while platform-native paths are evaluated.
- **Memory quality bridging** — Local 7B models can extract facts but may produce imprecise relationship classification JSON. When the phone connects to a larger model (home server or user-approved API call), queued locally-extracted memories should be re-evaluated by the larger model for accuracy before permanent storage. Design the re-check protocol here.

**Goal:** Identify which format(s) to target for v1.1 Android launch; ship CPU-path GGUF as baseline while NPU investigation continues.

---

### Private video playback (later; Matt 2026-10-27)

Play a YouTube video inside Zynkbot without leaving a trace, the way DuckDuckGo's Duck Player does: the video is loaded through YouTube's no-cookie embed inside the app's own view, so no watch history, no recommendations, no ads tied to a person, and nothing on a YouTube account. Two ways to build it, from cheap to thorough: (1) the no-cookie embed in the app's view, which still fetches the video from Google's servers (they see an address, not a person); (2) a privacy front end such as Piped or Invidious, self-hosted or a trusted public instance, which fetches the video on the user's behalf so Google sees the instance instead. A natural companion to web search: "play the video from that page". Not before 1.0.

### Keeping track of things from other apps (Matt, 2026-12-11; later, not built)

"YouTube is terrible at keeping track of what videos you've commented on ... What if I wanted to say, hey Zynkbot, remember this video I commented on so I can find it again?" Most of the pieces exist: Zynkbot is in every app's Share menu, and "remember this" keeps a memory on request. What is missing is the join. Today a link shared into Zynkbot becomes a text file in the share folder. To build: a shared link opens a small card, "What is this?", with a line to type or say ("a video I commented on"), and is kept as a memory with the link, the page's title and the day. Asking "which videos did I comment on?" then finds them, and each answer carries its link. It would be a kit, since it gives the memory a job; a name is not chosen. Nothing is fetched from the other app's account: Zynkbot keeps only what the person hands it.

### A kit for loosening one company's hold on your devices (Matt, 2026-12-11; later, not built)

Matt's case is Google: every device signed in to one account is tied to every other, and the account learns which devices are whose and where they are. The kit would be a guided walk, not a tool that reaches into anyone's account: which of your devices are signed in to what, how to give a household device (a television, a tablet that stays at home) an account of its own, which sign-in prompts and location links can be switched off and what each one costs you in convenience or in real security, and a list kept in memory of which device uses which account so the person does not have to remember. It says plainly which of these protections are worth keeping. It fits beside the phones without Google that some of the project's users already carry.

### An Authenticator kit (Matt, 2026-12-11; later, not built)

"Could we have an authenticator app instead of using Google Authenticator?" Yes. The six-digit sign-in codes are an open standard (TOTP, RFC 6238): any app can make them from the secret inside the QR code a website shows, and Zynkbot already scans codes with its own scanner. The kit would hold the secrets on the device, show the current code for each account, and work with no network. Two things the usual apps do badly would come from what is already here: ZynkSync carries the accounts to the person's other devices without a company in between, and Zynk Backup keeps an encrypted copy, so a lost phone does not lock anyone out. It belongs beside the kit for loosening one company's hold. Conditions before it is built: the secrets live in the system's protected key store and open only behind the screen lock; they are never a memory, never in a prompt and never sent to a model; a way in from other authenticator apps and a way out; and it waits for the outside security review, because a fault here costs a person their accounts. Listed grayed under "Later" on the Kits page from 11 December, with the Calendar kit.

### A wider look (Matt, 2026-12-11; to go with Second opinion mode in v1.1, not built)

"How can we use that? Some kind of extrapolate feature somewhere within Zynkbot?" The asks that opened the map on 11 December (`labs/collaboration_history/ASKING_FOR_WHAT_WAS_NOT_ASKED_2026-12-11.md`) can be one button under an answer, "Look wider", with three choices: ways forward that were not mentioned, each with its cost; what the person is not asking; and the same matter seen by two or three named others, chosen for the subject (a reviewer, the least technical person who will use it, a rival). Second opinion mode sets two models' answers side by side; this asks one model in other ways. Both give the person more than the one answer, so they belong together. Zynkbot has one advantage over a plain chat here: it remembers the person's project, so the unasked questions can be about their case. Conditions: every voice that is not Zynkbot's own is labeled as such on each line (the day's own failure was a rival's "I" taken for the assistant's opinion); it says that the list is not complete and that asking twice gives different paths; and it is measured first, because the on-device model may be too small to do it well, in which case the button shows only when a larger model is answering.

### Branching a conversation (Matt, 2026-12-11; later, not built)

Seen in another assistant: from any point in a conversation, start a second one that carries everything said up to there and goes its own way, leaving the first as it was. It is not the Quick window, which starts from nothing and keeps nothing. To build: "Branch from here" on a turn makes a new conversation holding a copy of the turns before it, named after the first; both are ordinary conversations afterwards. Open question: whether a memory made in a branch says which branch it came from.

### SDK Foundation (Co-primary Track)

Early groundwork for the developer platform. Full SDK public release is v3.0; v1.1 establishes the internal architecture so the surface area is stable before exposing it externally.

- **Define clean internal API boundaries** — Identify the Rust modules that become SDK-facing (memory system, containment layer, ZynkSync protocol, safety classifier). Ensure each has a clear interface contract, not just internal use.
- **Snap-in architecture hardening** — Snap-ins are the primary SDK extension point. Finalize the data contract and lifecycle hooks so third-party snap-ins can be built against a stable interface.
- **Documentation-first approach** — Write the SDK developer guide before the public release. Internal use forces discovery of gaps.
- **CLI scaffold for snap-in development** — Basic tooling for creating, testing, and packaging a snap-in locally.

---

### User Profile Enhancements

- **User profile update mechanism** — The onboarding process writes a `user_profile.json` file containing the user's full name, preferred name, and age at the time of onboarding. Currently there is no way to update these values after the fact short of re-running onboarding. Add a simple profile editor (accessible from Settings or Memory Manager) that lets the user update any field. Future profile fields to consider adding as use cases emerge: date of birth (to derive age automatically), timezone, occupation, preferred language, pronouns. The JSON structure is intentionally open-ended so new fields can be added without breaking existing reads.

### Companion Layer Enhancements

- **Push notification reminders** — Full OS-level reminders via `tauri-plugin-notification` (cross-platform: Linux, Windows, macOS). User sets lead time (e.g., 1 day, 1 hour before); reminders fire even when the app is minimized. Requires background scheduler and notification permission handling per platform. Builds on the startup date surfacing added in v1.0.

- **Emotional State Awareness** — Detect user's emotional tone before the main LLM call
  - Lightweight sentiment/distress classification on user input
  - Adjust response framing based on detected state (distress, frustration, neutral, positive)
  - Builds continuity across sessions without the user having to re-explain - elaborates/causes chains
- **Per-User Tone Adaptation** — Learn and match individual communication style over time
  - Store tone preferences derived from feedback and conversation patterns
  - Adjust formality, verbosity, and directness per user
  - Stored locally; never inferred from external data

- ~~**Atomic fact extraction with elaborates-linking (deferred from v0.9)**~~ ✅ **Shipped 2026-10-24 in the pipeline rewrite:** one memory per fact (call 2, up to three per message), facts from one message linked to each other as `related` with the note "said in the same message" (`elaborates` was folded into `related` by migration 0022). Original item: Currently the LLM prompt asks for one MEMORY_EXTRACT line per user message, combining all personal facts from that message into a single compound memory. Compound storage relies on semantic similarity to surface relevant fragments — e.g. "User has two nephews John (8) and Jack (9)" should match queries about either name or either age. If user feedback during v0.9 shows retrieval missing on specific sub-facts (e.g. "how old is Jack?" failing to surface the nephew memory), switch to atomic extraction:
  - Change the MEMORY_EXTRACT instruction in `conversation_engine.rs` to emit one line per distinct fact instead of per message
  - Each fact becomes its own memory row with a focused embedding
  - Co-extracted facts from the same message get auto-linked with an `elaborates` relationship (the plumbing for this already exists in `lib.rs` since the SQLite migration — see commit `84136f4`, `if stored_ids.len() > 1` block, currently dormant under compound prompting)
  - Trade-off: richer relationship graph and sharper per-fact retrieval, at the cost of fragmenting the user's original phrasing across multiple memories and a denser `elaborates` edge set in the graph view
  - Defer until retrieval issues are observed in practice; don't pre-optimize

(Slim system prompt for local models — implemented in v0.9; previously this section listed it as deferred. See `conversation_engine.rs::build_prompt` where `is_api_model == false` now branches to a ~350-token slim system prompt that preserves all behaviors but condenses the voice section and MEMORY_EXTRACT examples. Necessary because KB context (~1.4k tokens) + the previous 1.2k system prompt + memory recall would overflow a 4K-window local model.)

- **Brainstorm mode** *(post-v1.0; noted 2026-09-07)* — A conversation mode that makes Zynkbot work the way a good design session with an AI works, drawn from how Matt used Claude on 2026-09-07: (1) offer directions the user would not have thought of, anchored to what already exists (the user's memories and documents), then let the user prune; (2) argue against its own recommendation on request, giving the strongest case for the other side; (3) ask for the constraints first (time, money, "must ship this week") before proposing a plan; (4) when something went wrong, ask for the evidence (log, screenshot, the actual text) before offering a theory. Implemented as a standing-instructions block plus two or three quick prompts ("Argue the other side", "What are my constraints?", "Show me the evidence first"), so it can ship as a kit. Pairs with the memory report: brainstorming from what Zynkbot already knows about the user is the point.
- ~~**One dictation engine everywhere**~~ ✅ *(build40, 2026-09-08)* — Done as described: OpenAiDictation.kt, Vosk fallback, selector carried to Kotlin. Original note: The Voice settings selector (Vosk offline vs. OpenAI Whisper) applies to the mic button only; the hands-free assistant session is Kotlin and always uses Vosk. Make the selector universal: the session records the utterance itself, ends it on silence by audio level, encodes WAV, posts to OpenAI's transcription endpoint with the stored key over the phone's own connection, and falls back to Vosk when there is no key or the call fails. About half a day of Kotlin plus phone testing; adds one to two seconds per turn and sends audio to OpenAI, which the modal already discloses.
- **Optional larger Vosk model** *(decision point: after the beta, shortly before release; noted 2026-09-07, timing set 2026-09-08)* — Keep the 68 MB small model as the default (works, and Play's base-download cap leaves no room for more). Offer the 128 MB en-us-0.22-lgraph model as a one-tap download in Voice settings for users who want better offline accuracy without sending audio anywhere; the unpack-from-APK path already has a download fallback to reuse. No Vosk model produces punctuation; that is Whisper's job.
- **Personal wake phrase** *(post-v1.0, with Elder Mode; product decision 2026-09-09)* — Everyone starts with "Hey Zynk". A custom phrase ("Hey Marvin") is a paid one-time feature: the phrase model is trained on the user's own computer from synthetic samples of the phrase (the way `hey_zynk` was), synced to the phone, and paired with the personal verifier trained from the user's own voice. Two models, two jobs: the phrase model decides "was the phrase said", the verifier decides "was it this person"; a generic phrase still needs the first, which is why the phrase is the paid part and the verifier stays free. Offer the first hundred beta users a free custom phrase in return for testing. Prerequisites: the verifier training moved from a script into the desktop app; the openWakeWord training pipeline packaged to run there. *A second route to look at (Matt, 2026-12-06):* teach the phrase on the phone itself: type or say the phrase, say it twenty times, then keep teaching with the "Was that you?" button. The pieces built for "Hey Zynk" carry over (the teaching page with its score, ten more instead of starting over, the button, retraining on the phone). What is missing is the first check: with no phrase model, a small classifier over the speech embeddings the phone already computes would have to pick the phrase out of everything said near the phone, the owner's own ordinary speech included, from twenty examples. That needs negatives of ordinary speech and has to be measured for false triggers before anything is promised; a "maybe" band that asks "Was that you?" is how it would learn. The two routes combine: the on-phone version works the same day, and a phrase model trained on the desktop replaces its first check when it is ready.
- **Pin the built-in voice as a character** *(back burner; Matt to decide later whether the default voice is acceptable; noted 2026-09-08)* — The phone's default offline English voice is distinctive ("Granny Z"). If it becomes a deliberate character rather than an accident, pin that voice by name in Voice settings so it is the same on every device and does not change with an OS update, keep OpenAI TTS as the smooth alternative, and say so in the tester notes.
- **News kit** *(post-v1.0; noted 2026-09-08)* — A one-time kit, like the others: the user names their sources as ordinary RSS feeds, Zynkbot fetches only those, directly, and produces a morning summary with the selected model: the stories most sources agree matter, the ones only one or two ran, and how different outlets frame the same event (grouped by story from the feeds alone, cruder than a bias service but private). Memory adds continuity ("you followed the Vermont flooding story last week; here is what changed"). Needs a feed fetcher/parser in Rust, a story-clustering step, and a summary prompt. A Ground News snap-in was the original idea; it waits on Ground News offering a public API, which as of this note they do not.
- **Photo references in memories** *(post-v1.0; noted 2026-09-07)* — A memory can point at a photo on the device instead of holding it. Use case from the kitchen kit: a daily screenshot of the bathroom scale. The app already takes and attaches photos; when one is attached with a vision-capable model in use, extract the fact into the memory text ("scale read 182.4 lb, 2026-09-07") and store only a link (content URI / path) to the image in the user's own photo album. The number survives even if the link does not. Broken links are tolerated by design: the Memory Manager shows "photo no longer available" and nothing else happens; no copying, no thumbnails, no image store, so the database stays small. Needs a nullable `media_ref` field on memories and a "view photo" affordance in the Memory Manager; the sync layer carries the reference but never the image.
- **Kit purchases** *(post-v1.0; noted 2026-09-07)* — Additional kits as one-time purchases: catalog shown in the app, purchase on zynkbot.com, unlock by a small signed license file verified offline (no account, no server call from the app). Desktop shows buy links; the Android build's buy link depends on Google Play's external-purchase policy at submission time (Play Billing rules vs. the *Epic v. Google* order) — worst case it says "available at zynkbot.com". Requires the sync tombstones (KI-028) before the "forget it and start again" promise is made to paying users.
- **Multi-step web search** *(post-v1.0; noted 2026-09-07)* — Today a question gets at most one web search: the model asks for a query, Zynkbot runs it, and the answer is synthesised from that one result set. Questions that need a second lookup (a fact that depends on the first answer, a comparison across two things, a date to resolve before the real search) come back thin or wrong. Fix: let the synthesis step request a follow-up search, run it, and fold the new results in, under a small budget (e.g. up to 3 searches per question, each shown in the transcript the way the first one is now). Auto-run the follow-ups when the first search was auto-run (hands-free); otherwise show each proposed query for confirmation as today. Working well enough for v1.0; schedule after.

- **Typed memory classification** *(exploration item)* — Zynkbot's memories are currently flat (a single `content` string with `namespace` and relationship edges). Claude Code's internal agent-memory system uses discrete *types* (user profile, behavioral feedback, project state, reference pointers), each with structured `Why:` and `How to apply:` fields that help the agent decide when to surface a given memory. Worth exploring whether Zynkbot could classify extracted memories into analogous types at write time — e.g. distinguishing a biographical fact ("has two nephews") from a stated preference ("prefers concise replies") from a relationship fact ("niece Emma's birthday is March 4") — and use the type to gate injection: biographical facts injected when the user asks identity questions, preferences injected always, relationship facts injected when the named entity appears in the conversation. Contrast with current behavior: all memories compete on cosine similarity alone, so injection is entirely retrieval-score-driven with no semantic role differentiation. This is an architecture exploration, not a bug fix; defer until retrieval quality issues motivate it.

### Conversation History Enhancements

**"What Did I Learn?" Digest** — A periodic summary view showing what you got out of your conversations, derived from the semantic memory system.
- Weekly and monthly digest views
- Digest entries link back to source conversations
- Topic grouping and message count per topic

**Thread Branching Chart** — Visual diagram (git-branch style) showing where a conversation went off-topic and how it returned.
- Per-conversation branch view accessible from message view
- Shows turn number where topic shifted, length of each branch, and return point

**Memory ↔ Conversation Linking** — Bidirectional link between the semantic memory system and the raw conversation log.
- In Memory Manager: "Source conversations" link on each memory entry
- In conversation history: annotation on messages showing which memories were extracted

**Resumed Session Summarization** — For very long conversations, auto-summarize earlier turns into a compact brief rather than overflowing the context window.
- Inject the brief as a system-level context note, followed by the most recent N turns verbatim

**Feedback Log Viewer** — Read path for the `message_feedback` table (thumbs up/down ratings already collected).
- `get_feedback_log` Tauri command: JOIN `message_feedback` with `conversation_messages` on `cm.id::TEXT = mf.message_id`, return rated responses with text, model backend, and timestamp
- `FeedbackLogPanel.jsx` modal: summary stats (total rated, 👍 / 👎 counts), list of rated responses with faded text preview and model/date metadata - with user consent, gather data on model preferences and usage
- "Feedback" button next to "History" in the Conversation header

**Export**
- Export session to JSON
- Export session to plain text / Markdown

### ZynkSync Enhancements
- **Namespace Filtering UI** — Checkbox in ZynkSync settings to select which namespaces sync
  - Database already supports `namespace` column and indexes
  - Backend filtering logic needed in `zynksync.rs`; UI controls in ZynkSyncPanel.jsx
  - Use case: keep "work" namespace local, sync "family" namespace
- **is_syncable Checkbox?** — Per-memory control in MemoryManager UI
  - Database already has `is_syncable` column (default true)
  - Add checkbox to MemoryManagerModal.jsx edit form
- **Sync Conflict Viewer** — UI to review past conflict resolutions
- **Selective Device Sync** — Choose which paired devices receive which namespaces

### Security
- ~~**TLS 1.3 Encryption** — Encrypt all ZynkSync/ZynkLink/ZChat traffic~~ ✅
- ~~**ZynkSync mTLS Device Authentication** — Sync-paired devices present their certificate during the TLS handshake; the server verifies it against the paired-device database. Pairing-bootstrap routes remain open; sync, Ollama proxy, and API-key propagation routes require a verified certificate.~~ ✅
- ~~**ZynkLink/ZChat mTLS Device Authentication**~~ Done 2026-12-10 (KI-181): certificates are exchanged when two devices link, and the file-transfer and messaging routes let a request in by certificate.
- **Audit Logging** — Comprehensive exportable logs for all network operations (who synced what, when)
- **Network request limits** — Per-connection body size cap, concurrent-request limit, and hard timeouts to prevent a paired device from exhausting CPU, RAM, or bandwidth on the host
- **OS Keychain / Android Keystore storage for API keys** — Currently stored in a plaintext `.env` file; migrate to the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service, Android Keystore) so keys are protected at rest even if the filesystem is accessible to another process
- **Credential vault** *(post-1.0; Matt, 2026-10-01)* — Passwords and payment details, the way Proton Pass holds them: encrypted at rest under a key the user holds (the backup key, with per-purpose keys derived from it, so there is one secret to keep), synced between the user's devices through the outbox like the API keys, and never readable by the model without a per-use authorization the model cannot forge. Prerequisite for any action that spends money ("buy this for me"), and the same lock the local database will want. Not before 1.0: the sync and the lock are the easy parts; the authorization step is the design work. **Note, 2026-12-09 (Matt):** his father will not use a password manager because he will not put his passwords on a cloud service; one that lives only on his own devices is the answer to that, and it could be a kit. Being on the device removes the risk of a breach at a provider, not the others: the database is not encrypted at rest yet, a phone can be lost, sync and backup would carry the passwords, and nothing in the vault may ever reach a model. So it needs its own encryption and its own unlock before anything else. Filling a password into another app or a web page the way Proton Pass does is possible on Android: an app can register as the system's autofill service and is then offered whenever a password box has the cursor. On a desktop that takes a browser extension. Not to be built now. **Sized, 2026-12-09 (Matt: "the actual password manager as an app probably isn't that complicated, is it? What about if we include the autofill for when you're on Android and the extension for when you're on your desktop?"):** four pieces. (1) The vault with sync and backup is the small one, because the outbox and the encrypted backup exist. (2) A lock on the device comes first and is real work on three systems: the database is plain SQLite and the backup key is a plain file (`backup.key`), so the vault needs its own key, held by the system's keystore or made from a master passphrase at each unlock, an auto-lock, and a wall between vault rows and prompts, logs, problem reports and the fine-tune export. (3) Autofill on Android (`AutofillService`: matching the app or the site's registrable domain so a look-alike gets nothing, a fingerprint before filling, an offer to save a new login) and (4) a browser extension that talks to the desktop app over native messaging are each larger than the vault, and the extension is where password managers are attacked most. Before a backup that carries passwords may sit in storage we host, the passphrase rule must change: the key is made with Argon2id from one salt that is the same for every user, and eight characters are enough (`derive_key_from_passphrase`). That is acceptable for one person's own bucket and not for many people's files in one place; a salt per account kept beside the backup, and a stronger minimum, are the fix. An outside security review before it is offered for bank passwords. After v1.0, in that order.
- **The user's record** *(design set 2026-10-27; encryption at rest is part 1)* — The conversation log is the user's record of what was said, and it must protect the user in every case, including the one where the device is taken and the user is made to unlock it; a journalist under a repressive regime is the test case. Four parts, in order. (1) **Encryption at rest** for the local database, under a key the user holds (the backup key, as in the credential vault above), so a seized device gives up nothing without the user. (2) ~~**Clean deletion**~~ ✅ 2026-10-27: SQLite now overwrites deleted rows (`SQLITE_SECURE_DELETE` in `.cargo/config.toml`); before, a deleted thread's bytes stayed in the file until it was compacted. Still to do: one compaction (`VACUUM`) at start, once, for what was deleted before this build, and the write-ahead log can hold old page images until its next checkpoint. (3) ~~**A seal the user makes**~~ ✅ 2026-12-09 *(backend 2026-10-27, `seal.rs`; the button, **Export a sealed copy** at the foot of an opened conversation in History, and **Check a sealed copy** beside it, 2026-12-09; a phone hands the file to the share sheet and keeps none)*: the user exports one chosen thread as a signed file, made with an Ed25519 key kept on the device, that shows the text has not changed since the seal was made and which device made it. The sealing time is the device's clock; a timestamp from a third party, only when the user asks for one, is what would prove the date to anyone else. (4) **Unrecorded threads**: a thread never written to the log or to memory, the per-thread form of what HIPAA mode does for everything. **Rejected:** a hash chain over every message (built and reverted 2026-10-27). It adds one fact to the record, "nothing was changed or removed afterwards", which helps the user only when they choose to show the record and certifies it against them when they are compelled to. Nothing in the database may work against its owner; evidence is made by the user, when they choose, about what they choose.
- **Prompt injection defense** — Memory content injected into prompts should be clearly delimited and labeled as untrusted data; LLM-extracted memories containing instruction-like text must not be able to override system-prompt behavior
- **Memory provenance and confidence** — Store the source conversation, extraction timestamp, model used, and a confidence indicator for each extracted memory; enables tracing incorrect memories back to origin and auditing extraction quality over time

### Ensemble Enhancements
- **User-selectable coordinator model** — Currently auto-selected (Anthropic → xAI → OpenAI → local); allow user to manually designate which model acts as coordinator. Critical: the coordinator's training biases shape how the synthesis frames consensus and uncertainty — two coordinators can reach opposite verdicts from identical responses. For sensitive or contested questions, coordinator selection is not cosmetic.
- **Per-question model presets** — Save favorite model combinations for specific use cases (e.g. "research" preset, "creative" preset)
- **Ensemble divergence / "Show disagreement" mode** — User-toggleable option for Ensemble queries. Coordinator instruction swaps from "synthesize into a unified voice" to "present each model's independent answer side by side, uncompressed, and analyze why they diverge." Model disagreement is an informative signal on judgment/forecasting questions where the current consensus synthesis structurally suppresses it. Effort: small — a prompt-template variant, not new architecture; the multi-model query infrastructure already exists.

### ZynkLink Enhancements

- **Android share-sheet target** *(small, high impact)* — Register Zynkbot as a share target in Android's share sheet so users can share any file directly into ZynkbotShare from any app. Add `<intent-filter>` for `ACTION_SEND` / `ACTION_SEND_MULTIPLE` with `*/*` MIME type; handle incoming `content://` URI in `MainActivity.kt` by copying to ZynkbotShare. Small Kotlin addition, no Rust changes.

- ~~**Android Storage Access Framework (SAF) migration**~~ *(superseded 2026-09-07)* — `MANAGE_EXTERNAL_STORAGE` is gone; files enter ZynkbotShare and the Knowledge Base through the system picker (see the Google Play block, item 3). A persistable folder grant remains a possible later enhancement. Original note: the build relied on `MANAGE_EXTERNAL_STORAGE` to see files placed in `Downloads/ZynkbotShare/` by other apps. Google Play restricts this permission heavily. Migration to SAF is the path to Play Store compliance. **Superseded again 2026-09-19:** the share folder is Zynkbot's own storage location (`ZynkShareProvider`), so any app can put files in it and Zynkbot owns them; no picker, no permission, no SAF.

  **Architecture change:** Introduce a `ShareSource` trait in Rust with two implementations — `tokio::fs` direct (desktop, Zynkbot-owned folders) and a Kotlin bridge (Android 11+ SAF-granted folders). All call sites in `scan_directory`, `handle_zynklink_download`, and the peer-download writer switch to the trait. First-launch flow gains a SAF folder-picker prompt on Android 11+.

  **Scope:** ~200–300 lines Rust, ~150 lines Kotlin, ~50 lines JS. 2–3 focused days including cross-device testing. Own branch.

  **Interim (historical):** `MANAGE_EXTERNAL_STORAGE` was declared and requested at first launch until 2026-09-07. KI-015 records the resolution.

- **File Upload** — Send files TO paired devices (not just download); requires write permission.
- **Streaming File Transfer** — Replace in-memory file buffering with chunked streaming. Current behavior loads the entire file into RAM on both ends before transfer; works but fails on large models when available RAM is close to file size. Fix: HTTP chunked transfer encoding, constant memory regardless of file size. Resumable transfers (HTTP Range) as stretch goal.
- **Federated Knowledge Base Query** *(post-Android-launch)* — Allow a paired user to query another user's KB in place, without documents transferring. Source documents never leave the owner's device; only top-k relevant passages are returned. Requires per-document sharing consent, query log visible to KB owner, and revocation per-peer or per-document.

---

## v1.3 — Android-Native AI + SDK Foundation (Q4 2026)

**Focus:** Three co-primary tracks: on-device AI research for Android, SDK Foundation groundwork, and companion/networking depth.

### Android On-Device AI Research

Local model inference on phones is a distinct architectural problem from desktop GGUF/llama.cpp. CPU-only GGUF models miss device NPUs entirely. Investigation needed:

- **Apple (iOS/macOS):** Core ML — Apple's Neural Engine runs Core ML models natively. Conversion tooling (coremltools) exists for common model families.
- **Qualcomm Snapdragon (Android):** QNN/ONNX — Snapdragon's Hexagon NPU is the dominant Android AI accelerator. Qualcomm AI Hub provides pre-optimized models.
- **Google Tensor (Android):** TFLite / LiteRT — Google's in-house NPU on Pixel devices.
- **Fallback:** GGUF/llama.cpp CPU inference — correct and functional, slower and battery-intensive. Universal baseline while platform-native paths are evaluated.
- **Memory quality bridging** — When the phone connects to a larger model (home server or user-approved API), queued locally-extracted memories should be re-evaluated by the larger model before permanent storage.

**Goal:** Identify which format(s) to target; ship CPU-path GGUF as baseline while NPU investigation continues.

### sqlite-vec: Indexed Vector Search

Current memory search is a linear scan — correct and fast at typical usage; degrades at very large memory counts. sqlite-vec adds approximate nearest-neighbor indexing so search stays fast regardless of memory count. Applies to both desktop and mobile.

### SDK Foundation

Early groundwork for the developer platform. Full public SDK is v3.0; v1.3 establishes internal architecture so the surface area is stable before external exposure.

- **Define clean internal API boundaries** — identify Rust modules that become SDK-facing (memory system, containment layer, ZynkSync protocol, safety classifier). Ensure each has a clear interface contract.
- **Snap-in architecture hardening** — finalize data contract and lifecycle hooks so third-party snap-ins can be built against a stable interface.
- **Documentation-first approach** — write the SDK developer guide before public release.
- **CLI scaffold for snap-in development** — basic tooling for creating, testing, and packaging a snap-in locally.

### User Profile & Companion Enhancements

- **User profile update mechanism** — add a profile editor (Settings or Memory Manager) to update name, age, and other onboarding fields after the fact. Future fields: date of birth (derive age automatically), timezone, occupation, preferred language, pronouns.
- **Push notification reminders** — full OS-level reminders via `tauri-plugin-notification`. User sets lead time; reminders fire even when the app is minimized. Requires background scheduler and per-platform notification permission handling. Builds on startup date surfacing (v1.0).
- **Calendar integration** — read-only access to the device calendar so Zynkbot can answer "what's on my calendar?" and incorporate upcoming events into memory/context. On Android: `READ_CALENDAR` permission + ContentProvider query via Kotlin bridge. On desktop: OS calendar API (iCal on macOS, EWS/iCal on Linux/Windows). Voice query "Hey Zynk, what's on my calendar?" reuses the wake-word intent framework from v0.9.5. Scope: read-only first; write (add event) is a separate feature.
- **Emotional State Awareness** — lightweight sentiment/distress classification on user input before the main LLM call. Adjust response framing based on detected state. Builds continuity across sessions via elaborates/causes chains.
- **Per-User Tone Adaptation** — learn and match individual communication style over time. Store tone preferences derived from feedback and conversation patterns. Adjust formality, verbosity, and directness per user. Stored locally.
- ~~**Atomic fact extraction with elaborates-linking** *(deferred from v0.9)*~~ ✅ shipped 2026-10-24 (one memory per fact, siblings linked `related`); see the v1.0 list.
- **Camera/image support in Ensemble mode** — route image attachments through Phase 1 so vision-capable models each analyze the image; non-vision models skip or receive a text description.

### Conversation History Enhancements

- **"What Did I Learn?" Digest** — periodic summary view of what you got out of your conversations. Weekly and monthly views; digest entries link back to source conversations; topic grouping.
- **Thread Branching Chart** — visual diagram (git-branch style) showing where a conversation went off-topic and how it returned.
- **Memory ↔ Conversation Linking** — bidirectional link between semantic memory and raw conversation log. In Memory Manager: "Source conversations" on each memory. In history: annotation showing which memories were extracted.
- **Resumed Session Summarization** — auto-summarize earlier turns into a compact brief for very long conversations; inject as system-level context followed by the most recent N turns verbatim.
- **Feedback Log Viewer** — read path for the `message_feedback` table. `get_feedback_log` command: JOIN with `conversation_messages`, return rated responses with text, model, and timestamp. `FeedbackLogPanel.jsx`: summary stats, list of rated responses. "Feedback" button next to "History."
- **Export** — session to JSON and plain text/Markdown.

### ZynkSync Enhancements

- **Namespace Filtering UI** — checkbox in ZynkSync settings to select which namespaces sync. Database and backend filtering already support this; UI controls in ZynkSyncPanel.jsx needed.
- **is_syncable Checkbox** — per-memory control in Memory Manager UI. Database has `is_syncable` column (default true); add checkbox to edit form.
- **Sync Conflict Viewer** — UI to review past conflict resolutions.
- **Selective Device Sync** — choose which paired devices receive which namespaces.
- **Conversation pins and user-chosen titles follow the thread across devices (after beta3).** Today `pinned` never leaves the device it was set on, and a synced session keeps its own auto-generated title even after another device renames it — the receiver only fills in a title when it has none (`zynksync.rs` conversation push/receive). Found 2026-09-20: after the OnePlus was wiped and re-synced, a thread Matt had renamed and pinned on the desktop came back unpinned with its original auto-title. Fix: carry `pinned` in the session push, and a "named by the user" flag so a chosen title wins over an auto one on receipt. Do alongside the sync refactor (pairing/outbox work), with harness tests.

### ZChat Enhancements

- **Group Chat** — multi-device group messaging with named groups and history.
- **File Attachments** — send files via ZChat (integrated with ZynkLink).
- **Message Search** — full-text search across past ZChat messages.

### Ensemble Enhancements

- **User-selectable coordinator model** — currently auto-selected (Anthropic → xAI → OpenAI → local); allow manual designation. Critical: coordinator's training biases shape synthesis framing — two coordinators can reach opposite verdicts from identical responses.
- **Per-question model presets** — save favorite model combinations for specific use cases.

### Security

- **ZynkLink/ZChat mTLS Device Authentication** — exchange certificates during ZynkLink pairing; move file-transfer and messaging routes behind verified-client-certificate middleware.
- **Audit Logging** — exportable logs for all network operations.
- **Network request limits** — per-connection body size cap, concurrent-request limit, and hard timeouts to prevent a paired device from exhausting host resources.
- **OS Keychain / Android Keystore for API keys** — migrate from plaintext `.env` to the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service, Android Keystore).
- **Prompt injection defense** — clearly delimit and label memory content as untrusted data in prompts; LLM-extracted memories containing instruction-like text must not override system-prompt behavior.
- **Memory provenance and confidence** — store source conversation, extraction timestamp, model used, and confidence indicator per memory; enables tracing incorrect memories and auditing extraction quality.

### Knowledge Base Enhancements

- **GPU/CUDA acceleration for embeddings** — offload sentence-transformer embedding model to GPU during document indexing; CPU fallback remains.
- **Word document (.docx) support** *(carried from v1.0 deferred list)*

### Visual Design — Revisit the Theme (no priority set)

- **Matt, 2026-09-20:** "I sometimes wonder if I should rethink the vampire color scheme... it is kind of ugly... it looks kind of basic." Prompted by using an app with a more polished look (this Claude Code / claude.ai interface) side by side with Zynkbot's current Dracula-derived dark purple theme.
- **Constraint to keep:** plain, spelled-out labels over cryptic icons — "I don't use symbols... it always pisses me off when I have to pause and figure out what symbols mean what." Worth reconciling before any redesign: the current UI already leans on emoji-prefixed labels throughout (🔗 Linked Devices, 📁 My shared folder, 📂 Open folder, 📎 Attach, ⚙ Indexing, ✕ Delete, 🎙️/🧠 section markers, and more added this session with Matt's own approval). A redesign either keeps the emoji as visual anchors next to full words (current pattern) or moves away from them — worth deciding explicitly rather than by default, since it directly touches what he said he wants.
- Not scoped: no palette, layout, or component decisions made yet. Needs its own pass — likely worth a proper design system reference the way other Anthropic-built interfaces use one, rather than incremental color tweaks.

### UI Internationalization (i18n)

- **UI text translation (buildable now):** extract hardcoded frontend strings into an i18next-based system with per-language JSON files. Toggle in settings, auto-detect system locale as default.
- **Voice/dictation language models:** Vosk offers non-English models; on-demand download per language, same pattern as existing model downloads.
- **Full NER/entity-extraction localization (deferred):** bert-base-NER is English-only; a genuinely multilingual pipeline is a real research project. Defer until there is evidence of demand for a specific language.

### Snap-in Enhancements

- **Therapist snap-in note export** — export session notes, insights, and conversation excerpts to plain text, Markdown, or PDF.
- **Google account management snap-in** — orchestrate Google account traffic on the LAN: one device acts as the coordinator, routing which device uses which Google account. Uses Android account management intents and LAN discovery via existing ZynkLink infrastructure. Useful for households with multiple Google accounts across multiple devices.

---

## v1.4 — Advanced Containment Modes (Q1 2027)

**Focus:** Production-ready containment for specialized use cases. The modes introduced as proofs-of-concept in v0.9 graduate to their full implementation.

### HIPAA Mode

- **AI-Based PHI Detection** — replace regex with a specialized model. Target 95–99% accuracy (current regex: 70–85%). Contextual understanding ("my social is 219907812" caught, not just "SSN: 219-90-7812"). Local inference only.
- **Audit Cryptography** — tamper-proof audit logs with digital signatures and append-only structure.
- **Role-Based Access Control** — multi-user HIPAA deployments (physician, nurse, admin roles).
- **BAA Template** — Business Associate Agreement template and compliance documentation.

### Guardian Mode Enhancements

- **Sovereign Mode: Crypto Integration** — read-only blockchain queries and transaction explanation (never sign transactions).
- **DeFi Safety** — phishing pattern detection, suspicious contract warnings, rug pull heuristics.
- **Filtering** — AI-generated content detection (text, image, audio); focus on allowing Zynkbot to function as a user-controlled content filter.

### Parenting Mode MDM Track *(if validated by v1.1 adoption)*

Device-level parental controls — factory reset protection, app-level restrictions — require Android Enterprise Device Owner provisioning. This is architecturally distinct from the Zynkbot-layer content filtering shipped in v1.1. If family package adoption warrants it, this track investigates Device Owner provisioning feasibility, GrapheneOS compatibility, and Play Store policy implications before committing to an implementation. Not scheduled; gated on v1.1 validation.

---

## v1.5 — ContainAI Services (Q2 2027)

**Focus:** Opt-in services for users who want them, without compromising the local-first architecture.

*Note: Cloud memory backup ships in v1.0. This version covers additional cloud service offerings.*

### Extended Cloud Services

- **Encrypted memory backup tiers** — extended retention, cross-device restore history, priority restore bandwidth.
- **Several backups to choose from, and undo-delete** *(added 2026-10-14)* — today Restore reads the single most recent backup, and deletions win over it (KI-094). Keeping the last few backups and letting the user pick one covers "I want last week's"; a trash that holds deleted memories for a while covers "I deleted that by mistake", which Restore is no longer the tool for.
- **Scheduled automatic backup** *(added 2026-09-22, Matt)* — an hourly or daily backup the user can switch on once they have their cloud account; today every backup is started by hand.
- **Family sync service** — cloud relay for family-paired devices that aren't on the same LAN.

---

## v2.0 — Advanced Memory Features (2027)

**Focus:** Enhanced memory capabilities and intelligence.

### Memory Decay & Re-surfacing

- Priority scoring for memories
- Automatic re-surfacing of relevant old memories
- "You mentioned this 6 months ago..." reminders
- Intelligent forgetting (reduce clutter from trivial memories)

### Threaded Recall

- Timeline view of related memories
- Story mode: "My journey with X" (e.g., "Career doubts: 2023–2025")
- Automatic thread detection and memory clustering by topic

### Mode-Based Memory Gates

- Memories accessible only in certain modes
- Child mode hides sensitive content
- Work namespace hidden in personal mode

### MemoryVault — Tamper-Evident Conversation Log

Hash chain integrity layer on top of the v1.0 conversation history tables. The basic log exists; this adds cryptographic tamper-evidence.

- Populate `entry_hash` and `prev_hash` columns (schema stubs already in v1.0 tables)
- Hash chain verification command — detects if any record has been modified
- Opt-in per user; export with hash chain intact for audit purposes

**Use cases:** Legal defensibility, clinical accountability, compliance audit trail for regulated industries.

### Advanced Conversation History UI

- **Topic Timeline** — group conversations by detected subject/theme with swim-lane visualization showing frequency and evolution over time.
- **Spatial Canvas View** — conversations as nodes on a 2D canvas (Obsidian/Miro style), AI auto-clustered by topic. *Highest complexity — design-phase item.*
- **"Past-Self" Queries** — ask Zynkbot questions about your own history: "What was I asking about in February?"

---

## v2.5 — Pattern Recognition & Self-Reflection (2027)

**Focus:** Help users understand themselves.

### Self-Analysis Tools

- Emotional tone tracking over time
- Decision-making pattern analysis
- Behavior drift alerts ("You used to do this daily")
- Self-contradiction markers ("This conflicts with April 2026")
- Personal hypocrisy detector

### Pattern Drift Analyzer

- Mood timeline visualization
- Value alignment view (actions vs stated principles)
- Habit formation/breaking tracker
- Life event correlation (mood shifts during major events)

### Intent-Outcome Tracker

- "I said I'd do X" → Did you actually do X?
- Goal consistency measurement and proactive reminders
- Accountability partner mode

### MirrorPath Snap-in

- Dedicated self-reflection workspace with AI-assisted journaling
- Pattern visualization dashboard; exportable reports (for therapy, coaching)

---

## v3.0 — SDK & Developer Platform (2027)

**Focus:** Enable third-party development.

### Zynkbot SDK

#### Core Modules
- **Containment Layer** — consent-based safety framework with pluggable modes and custom rules
- **Memory System** — hybrid semantic + entity search, relationship detection, namespace support
- **ZynkSync Protocol** — cross-device synchronization with conflict resolution framework
- **HIPAA Framework** — PHI detection, memory system disable, audit logging, compliance helpers
- **MemoryVault** — hash-chained conversation history log (tamper-evident, opt-in, local)
- **GDPR Framework** — right to erasure, data portability export, breach notification workflow
- **Snap-in Architecture** — domain-specific workspaces

#### Developer Tools
- SDK documentation and tutorials
- Code examples and templates
- Testing framework and debugging tools
- CLI for snap-in development

#### Snap-in Marketplace
- Snap-in discovery and installation
- Developer accounts and publishing
- Revenue sharing model with quality assurance and vetting
- User reviews and ratings

### Licensing Model
- ✅ Free for permitted community uses
- 💰 Paid commercial licensing (tiered pricing)
- 🤝 Revenue supports community source development

---

## v3.5 — Professional Snap-ins (2027–2028)

**Focus:** Domain-specific applications built on the SDK.

### Healthcare
- **Patient Portal** — PHI-aware conversation logging
- **Symptom Tracker** — medical history with privacy controls
- **Medication Reminder** — AI-assisted medication management
- **Therapy Journal** — HIPAA-friendly session notes

### Education
- **Homework Helper** — child-safe tutoring
- **Study Planner** — adaptive learning schedules
- **Research Assistant** — citation management, note-taking
- **Language Tutor** — conversational practice

### Professional
- **Legal Assistant** — case notes, client tracking
- **Financial Advisor** — budget tracking, investment notes
- **Project Manager** — task scaffolding, team collaboration
- **Writing Coach** — long-form writing assistant

### Personal
- **Fitness Tracker** — workout logging, nutrition advice
- **Relationship Manager** — gift ideas, important dates
- **Travel Planner** — itinerary builder, trip memories

---

## v4.0 — Foundation & Ecosystem (2028)

**Focus:** Long-term sustainability.

### ContainAI Foundation

#### Structure
- Nonprofit incorporation (501(c)(3) or equivalent)
- Board of directors establishment
- Governance model (community input)
- Grant programs for aligned developers

#### Revenue Model
- 💰 Zynkbot premium snap-ins
- 💰 SDK commercial licensing
- 🤝 Corporate sponsorships (privacy-aligned companies)
- 🎁 Individual donations and grants

#### Programs
- Security audit funding
- Privacy research grants
- Community project support
- Educational initiatives

### Partner Integrations

- **Proton** (VPN, encrypted email, calendar)
- **Signal** (secure messaging)
- **Tutanota** (encrypted email)
- **Jitsi** (video conferencing)
- **Nextcloud** (file storage)

---

## Research & Experimental Features

*Unscheduled — requires research, external dependencies, or community interest.*

### Advanced Networking

- **Mesh Networking** — device-to-device communication without any network infrastructure.

  **Why this matters:** Zynkbot's current networking requires a shared local network. There are situations where even a hotspot isn't viable: active infrastructure suppression, remote environments, or contexts where creating a WiFi network draws attention. Bluetooth and WiFi Direct allow two devices to communicate directly without any intermediary.

  **Target platform:** Primarily mobile (Android/iOS). Meaningful once Mobile is production-ready.

  **Planned capabilities:**
  - Bluetooth pairing for ZynkLink contact exchange (replaces IP-based pairing)
  - ZChat delivery over Bluetooth when no network is available
  - ZynkLink file transfer over Bluetooth or WiFi Direct
  - Mesh relay: messages hop between devices to reach a destination out of direct range

  **Prior art:** Briar (open source) demonstrates this architecture works for secure messaging under network suppression.

- **Tor Integration** — anonymous remote sync over Tor hidden services (experimental, performance trade-off).
- **Sneakernet Mode** — USB-based sync for air-gapped environments; export/import memory snapshots.
- **Delta sync for large model files** — for syncing GB-scale local LLMs between devices that already have a previous version, transfer only changed portions (rsync/zsync principle) rather than the full file. Only helps on updates between devices that already share a baseline; first-time transfer still requires the full file. Low priority; most relevant to the sneakernet/rural-deployment use case.

### AI Enhancements

- **On-Device Fine-Tuning** — LoRA adapters trained on user's conversations (never leaves device).
- **Multimodal Models** — local CLIP for image embeddings, image memory retrieval, visual QA.
- **Hallucination Detection** — confidence scoring, source verification.
- **Explainable AI** — step-by-step reasoning display.

#### Epistemic Humility / Refuse-on-Contradiction

**Status:** Research spike, not scheduled. Post-1.0.

**Concept:** A reasoning-integrity layer that detects when a query or its supporting memory context is internally contradictory, or when available evidence is insufficient, and responds with a structured "I can't answer this confidently — here's the conflict / here's what's missing" instead of collapsing into a hallucinated answer.

**Why it fits:** Zynkbot already has the two primitives this needs:
- Contradiction detection over the memory graph.
- Ensemble mode — independently-trained models disagreeing is already a usable uncertainty signal.

**Why deferred:** Non-blocking, post-launch, and needs measurement before it's worth building. A concrete failure class must be defined and a test set assembled before any code is written.

### Personal Ethics Layer

- **Custom Constraint Flags** — user-defined guardrails ("don't help me lie unless in Sovereign Mode").
- **Value Alignment Scoring** — actions vs stated principles.
- **Ethical Dilemma Advisor** — explore decision consequences.

### Crisis Support

- **Crisis Companion Mode** — grounded language, breathing exercises, resource directory.
- **Panic Attack Assistant** — guided calming techniques.

### Privacy Innovations

- **Homomorphic Encryption** — search encrypted memories without decrypting (research phase).
- **Federated Learning** — collaborative model improvement without data sharing.
- **Open delivery network: ordering without the middleman (idea, Matt, 2026-11-18)** — the question was whether a distributed network could assign food deliveries directly between restaurants, drivers and customers, so that no DoorDash-style platform sits in the middle taking twenty to thirty percent of every order, and whether Zynkbot could be the software that does it. The honest answer, in parts. *What is easy:* the matching itself. Posting an order, finding a nearby driver, agreeing a price and a route is a small program; a dozen open-source projects and every co-op that has tried this had it working within months. *What the middleman actually sells, and why it survives:* (1) trust between strangers: the customer pays before the food exists and the restaurant cooks before anyone has paid, so somebody must hold the money in escrow, refund a wrong or cold order, and eat the loss when a driver disappears with it; (2) liability and insurance for the driver's car, the customer's allergy, the slip on the restaurant's step; (3) demand aggregation: a driver only waits in a town where there are enough orders tonight, and a restaurant only signs up where there are enough drivers, which is a chicken-and-egg problem that platforms solve by burning investor money for years; (4) dispute handling, identity checks, tax reporting and payment-card compliance, all of which are boring, expensive and mandatory. Every one of those is a cost the platform's cut pays for; a network without the platform has to pay for them some other way or not have them, and the customers notice. *Prior attempts:* driver-owned co-ops (LoCo in Colorado, Coopcycle in Europe) run on exactly this idea and stay local and small, because the trust and insurance layers do not scale without a company behind them; India's ONDC is a government-backed open protocol for commerce that any app can speak, which separates the "find and order" part from the "who is liable" part, and it is the one model that has reached real volume. *Where Zynkbot fits:* not as the network. Zynkbot is a personal assistant on the customer's own device; its natural role is the customer side of an open ordering protocol, if one exists in the user's country: the user says what they want, Zynkbot speaks the protocol to the restaurants and drivers that have joined, keeps the order history in the user's own memory, and no platform learns the user's habits. The escrow, insurance and dispute layers would still have to be someone's business, probably a small fee per order charged by a co-op or a payment provider, not by Zynkbot. *Verdict:* a real problem and a worthy one, but a separate company, a legal structure and years of local groundwork, not a feature. Parked here so the thinking is not lost; the only Zynkbot-side work it would ever imply is "speak an open commerce protocol", which belongs with the SDK and snap-ins after v1.0.
- **Device-separation kit (idea, Matt, 2026-11-18)** — a one-time purchase installed on every device that stops Google services from tying the household's devices and accounts to each other. Prompted by a fresh sign-in on a phone that offered, as if it were the obvious choice, to put that account on the Android TV box found on the same network. What a kit can do: stop the local discovery those offers ride on (multicast and Cast/DIAL discovery, Bluetooth "nearby device" scanning, and Google Play services' network access to the LAN) with per-device firewall rules and a router profile (client isolation or a separate network for the TV and the phones), plus a written setup for keeping one account per device. What it cannot do: undo linking Google already holds server-side for devices signed into the same account, or stop prompts that come from the account rather than the network; and blocking discovery also blocks casting and nearby sharing, which the user has to accept. Honest shape: a guide plus configuration, a Zynkbot snap-in at most, competing with free tools (NetGuard, RethinkDNS, GrapheneOS's own controls) by doing it for the user. Not scheduled; parked here so the idea is not lost.

### Secure Vault (Passwords & Financial Info)

A local-first, LAN-synced credential vault built on Zynkbot's existing architecture. No third-party servers at any layer.

**Why this fits:** Part of the infrastructure is in place: TLS-secured sync between the person's own devices, ED25519 device pairing, and a backup that is encrypted on the device before it leaves. The philosophical stance already matches the ideal password-manager posture. (Corrected 2026-12-09: this line said "encrypted SQLite storage". The database is plain SQLite and has never been encrypted on the device, which is why the vault needs its own lock first.)

**What makes this hard:** Separate encryption subsystem (Argon2id, AES-256-GCM, `zeroize`), new threat model (device-unlocked compromise), autofill integration per platform (Android Autofill Framework, iOS Credential Provider, browser extensions), regulatory surface if card numbers are stored, and strict last-writer-wins sync (conflicts on passwords are dangerous, unlike memory conflicts).

**Why deferred:** Far future. Warrants a dedicated security audit and separate design document. Not before v2.0 at the earliest.

---

## Platform Expansion

- **iOS** — Tauri Mobile for iPhone/iPad (App Store limitations and background sync challenges to navigate).
- **Web Version** — browser-based, API-only, limited offline capability; use case: Chromebook, public computers.
- **Raspberry Pi** — headless mode for a dedicated home server; low-power 24/7 family or team instance.
- **Automatic updates** *(far; Matt, 2026-12-09: "Forget about automatic updates for now. Just put it on the far roadmap")* — a second box under "Check daily for the latest version" that lets the app install a new version by itself. On the phone only a store can do that, and Google Play will once the app is there; on Windows the installer could; on Linux only the AppImage. Until then the app says when a newer version is out and the person installs it.
- **Enterprise / multi-user deployment** — a separate server-based, centralized-database implementation exists nearly complete from before the SQLite migration. If enterprise interest emerges, finishing it is a targeted effort, not a ground-up build.

---

## Long-Term Vision (2028–2030)

**Privacy-first AI at scale**
- Demonstrable alternative to surveillance capitalism at scale
- Privacy-first AI becomes a mainstream expectation, not a niche

**SDK as the Standard for Privacy-First AI**
- Healthcare, education, legal, and finance sectors with compliance frameworks built on transparent architecture
- Active ecosystem of third-party applications

**ZOS — an operating system you talk to** *(idea noted 2026-10-01, Matt; far future, feasibility unknown)*
- Take GrapheneOS as the base and build the first privacy-first operating system whose interface is a local AI you speak to — Zynkbot — rather than apps you tap. Dictate an email and it is sent; ask it to pay someone and the payment is made; all of it on the device, nothing leaving that you did not send.
- Identity that belongs to the person: an encrypted, possibly blockchain-backed user identity that no government or corporation issues or can revoke. The seed is already in the code — a device is its certificate and its id, a user is a key, a backup phrase reclaims both — and the identity work in step 4 of the sync rebuild is the first brick.
- Working name: **ZOS**, for Zynkbot Operating System or Zynk Operating System. (z/OS is IBM's mainframe system; "Zynk OS" avoids the collision.)
- Not planned, not estimated, not before everything above. Recorded so the name and the direction are not lost. This is the one place the app-level-only rule (v0.9.5, "no GrapheneOS/AOSP fork") would be set aside, and only at this horizon.

**The brain of a household robot** *(idea noted 2027-01-01, Matt; far future, nothing planned)*
- Matt, watching humanoid robots learn to play soccer: if people one day have such robots working in their homes, "they're going to want the brain to be Zynkbot, something that keeps everything private."
- A robot that lives in a home sees and hears everything there. What it remembers would be kept on the machine itself and under its owner's control, which is what Zynkbot does on a phone and a computer today.
- Not planned, not estimated, not before everything above. Recorded so the direction is not lost.

**Self-Sustaining Ecosystem**
- Revenue from premium snap-ins, SDK licensing, and donations
- Active developer community
- Partnerships with privacy-focused organizations (EFF, Signal Foundation, etc.)

---

## What We Won't Build

**To maintain focus, we explicitly won't:**
- ❌ Engagement optimization (anti-user)
- ❌ Data selling or sharing (anti-ethics)
- ❌ Proprietary lock-in without source visibility
- ❌ Dark patterns or manipulation (anti-transparency)
- ❌ Central servers for sync or storage
- ❌ Telemetry or analytics

---

## Community Involvement

**How to contribute:**
- Open GitHub issues for feature requests
- Comment on existing roadmap items
- Submit pull requests for features you want to build
- Join discussions about priorities

**Contact:** matt@containai.ai
**GitHub:** https://github.com/MSkill1/zynkbot

---

## Versioning Philosophy

- **v0.x** — Pre-1.0 development (current)
- **v1.x** — Stable releases: core companion + domain snap-ins
- **v2.x** — Advanced memory features
- **v3.x** — SDK and developer platform
- **v4.x** — Foundation and ecosystem

Each major version focuses on a specific theme. Minor versions add features within that theme.

---

*This roadmap is a living document. Priorities may shift based on community feedback, technical discoveries, and resource availability.*
