<!-- Written by Claude; every statement checked against the code on branch local-model, last full pass 2026-10-27 (beta 5). Matt reviews all documentation before 1.0. -->

# Zynkbot on Android: user guide (beta)

This guide is for anyone installing Zynkbot on an Android phone, including beta testers. It describes what the app does today, as built. Where a term needs explaining, the explanation is on the same line.

## 1. Installing

Beta testers are invited through Google Play. If you received an invitation link, open it on the phone, tap "Join", then install Zynkbot from the Play Store like any other app. Updates arrive through Play.

Without an invitation, you install it from a file:

1. On the phone, open the GitHub Releases page: https://github.com/MSkill1/zynkbot/releases/latest
2. Download the `.apk` file. An APK is an Android install package. The build is for arm64 phones, which is every mainstream Android phone from the last several years.
3. Tap the downloaded file. Android asks you to allow installs from this source (your browser or file manager); the exact wording depends on the Android version. Allow it. This is asked once per app that installs things, not every time.
4. Tap Install, then Open.

Minimum Android version: 8.0. Newer is better; some features below only exist on newer versions and say so.

## 2. First launch: the permission prompts

Zynkbot asks for permissions one at a time, in this order. Each prompt waits for you to answer before the next one appears.

1. Microphone. Needed for the mic button in the chat and for hands-free "Hey Zynk". Without it the app still works as a text chat.
2. Notifications (Android 13 and newer only). Zynkbot shows two quiet, permanent notifications while it works in the background: "Listening for Hey Zynk" and "Memory sync active". Android requires a notification for any app that keeps a microphone or network task alive in the background. If you decline, those background tasks may be stopped by the system.
3. Digital assistant role (Android 10 and newer). Android asks whether Zynkbot should be your phone's assistant app, the role Google Assistant normally holds. Some phones refuse to show that question (the Pixel test phone, running GrapheneOS on Android 17, does); then Zynkbot opens the phone's "Default digital assistant app" screen for you and you pick Zynkbot there. Saying yes lets Zynkbot listen and answer on top of any app and on the lock screen, and lets the wake-word listener come back after a reboot without you opening the app. This prompt appears once per install. If you decline, hands-free still works but in a reduced form (see section 3).
4. Local network (Android 16 and newer only). Lets Zynkbot talk to your other Zynkbot devices on the same Wi-Fi for syncing, file sharing and ZChat (section 8). If Zynkbot is only on this one phone, declining is fine.
5. Battery (from the second start, once). Android asks whether Zynkbot may ignore battery optimization. Saying yes keeps the background sync and the "Hey Zynk" listener from being frozen by the phone after a few hours off screen, which some phone makers do (seen on a OnePlus). Zynkbot asks only once.

To grant the assistant role later: open the phone's Settings, then Apps, then Default apps, then Digital assistant app, and choose Zynkbot. On a Pixel the screen is titled "Default digital assistant app" and lists every installed assistant, including one installed from a file. Menu names vary by phone maker.

Zynkbot does not ask for "all files access" or for access to your photos. Files reach the app through the system file picker, which needs no permission.

The Back gesture puts Zynkbot in the background instead of closing it, so "Hey Zynk" and sync keep running. **Tours.** A page that has a tour shows a **Tour** button in its heading: words on a screen, a sentence at a time, saying what the feature is for and how to use it. Pause it, step back and forth, and at the end pick one of the tours that follow from it. **Take the tour** in Getting Started begins with the basics.

System Controls (the **Settings** button beside Send) has a "Help and documentation" row that opens these guides on the web. Getting Started is the first row until you have been through it or uncheck its box; after that it is under Advanced, with Ensemble, ZynkLink and the experiments.


## 3. Talking to it hands-free

Two things happen when you talk to Zynkbot: the phone listens for the words "Hey Zynk", and then turns what you say next into text. Both can run entirely on the phone.

- The wake-word listener always runs on the phone. Its models ship inside the app; nothing is downloaded and no audio leaves the device.
- Turning your speech into text (dictation) uses an offline engine called Vosk by default. It runs on the phone with no internet connection, and the audio never leaves the device.
- If you prefer, you can switch dictation to OpenAI Whisper, an online service that returns better punctuation. Then, and only then, each recording is sent to OpenAI. OpenAI's published API data policy (read 2026-09-09) says API data is not used to train its models and lists the transcription service as keeping no audio for abuse monitoring; its general rule for other services is up to 30 days. Section 6 explains how to choose.

Hands-free is off until you turn it on. In the app, open System Controls (the **Settings** button beside Send), then the Voice page, and switch on the wake word under "Hey Zynk".

What happens, step by step:

1. Say "Hey Zynk". The phone plays a short chime. If Zynkbot is your assistant app, a green Z appears near the bottom of the screen, over whatever is there, including the lock screen. The screen lights up if it was off.
2. Speak your question after the chime.
3. When you stop talking, Zynkbot waits about a second and a half of silence, then plays a second, shorter tone. That tone means your words were sent.
4. The Z changes from a slow pulse (listening) to a running light (thinking).
5. The reply is spoken with the phone's built-in text-to-speech voice, sentence by sentence as it arrives. Zynkbot picks the best-quality English voice installed on the phone. The question and the reply are also added to the current conversation thread in the app. If the answer needed a web search, the reply in the thread shows a "View n search sources" line you can open.

Limits on one listen:

- If nothing is heard for 6 seconds after the chime, Zynkbot closes with the short tone and does nothing else.
- One listen is capped at 30 seconds. This is a fixed limit set in the app, not a limit of either dictation engine; anything said after 30 seconds is cut off.
- A tap on the Z cancels, whether it is listening or speaking. You hear the short tone, and the phone goes back to waiting for "Hey Zynk".
- Open the app while Zynkbot is speaking and a red **Stop speaking** bar is just above the message box. Tap it to cut the reply off.
- Zynkbot answers one question per wake. It does not keep listening after a reply. Say "Hey Zynk" again for the next one.

When it does not answer you: "Was that you?" Zynkbot answers only the voice it was taught (section 5), and a new voice profile does not yet know every way you say "Hey Zynk": tired, quiet, from the next room. When the phone hears the words but does not take the voice for yours, and the screen is on, a card appears in the middle of the screen for ten seconds, with no sound: "Was that you?", a green **Yes** and a red **No**. Tap Yes if it was you. Zynkbot chimes and listens for your question at once, and it keeps that recording as yours, so the next version of your profile knows that way of saying it. Tap No if it was not you (the television, someone else in the room, a word that only sounded like it): the card goes at once and the phone keeps that sound as an example of what is not you, which teaches it just as much. Left alone, the card goes away after the ten seconds. Yes is the main way the wake word gets better over time: everyday use teaches it only from wakes it already recognized with confidence, while a Yes teaches it the ones it missed. The profile is rebuilt after every five new recordings of you. The card is a sign that the profile is still learning, not a permanent part of using Zynkbot: each answer sharpens what the profile accepts, so it rejects you less and is fooled less, so the card appears less and less. Expect it often in the first days on a new phone and seldom after that; a phone that knows you well has no reason to ask. The card appears only when the phone is in doubt (2026-12-06). A profile built from forty or more of your recordings is believed when it is sure: a sound far from your voice, such as the television, is ignored without a card, and only one that came close to your voice is asked about. A newer profile cannot be sure yet (a twenty-recording profile has scored its own owner as "certainly not him"), so it asks about any rejected "Hey Zynk", and then keeps quiet for ten minutes after a No or a card you left alone, so a television in the room shows one card and not a dozen. The card does not appear with the screen off, while the phone itself is playing sound, or while Zynkbot is already listening or answering.

Without the assistant role, "Hey Zynk" still works, but there is no Z on screen, nothing to tap to cancel, and dictation always uses the offline engine (section 6).

The power button is the other way in. If your phone's "press and hold the power button" gesture is set to the digital assistant (the Pixel's setting is under Settings, System, Gestures; other phones put it under Buttons or Gestures), holding the power button opens Zynkbot's voice prompt directly, with the same chime and the same green Z, and it works whether or not Hey Zynk is listening. If "Hey Zynk" ever does not answer, hold the power button and ask that way. The button does nothing for Zynkbot while the gesture is set to the power menu instead.

Phone calls and other apps' recordings: during a phone call (a normal call, or a voice or video call in another app) and while another app is using the microphone (a voice memo, another assistant), Zynkbot pauses its listening and takes the microphone back when the call or the recording ends. If the end of another app's recording is missed, Zynkbot checks again after two minutes and takes the microphone back when it is free. Before 2026-11-18 a phone call left Zynkbot deaf until Hey Zynk was switched off and on again (KI-109).


After a restart. If Hey Zynk was on, it comes back on its own about a minute after the phone boots, without opening the app (the Voice page switch "Start listening when the phone starts", on by default). If the phone refuses, a notification "Hey Zynk is off since the restart" offers a tap that starts it. Measured working on a Pixel 10 Pro XL and a OnePlus 12R, 2026-10-25.

Conversation modes. The Mode control beside the conversation title (Normal, Tool, Debate, Premise, Editing) changes how the model answers for that conversation; tap it for a one-line description of each. It goes back to Normal when the app is reopened.

## 4. What it does without asking a model

The full list of what you can say, kit by kit, is in the app: System Controls, Voice, **View Voice Commands**. Each kit's own window has a mic beside its add box, to say an item instead of typing it, and a **Voice commands** button that opens the list at that kit.

Some requests are handled on the phone and never sent to a model. Numbers can be spoken as words ("ten minutes") or digits.

The time and the date (since 2026-12-09). "What time is it?", "What's the date?", "What day is it?" and "What's the date and time?" are answered by the app from the phone's own clock, typed or spoken, with no model asked: "It's 3:40 PM.", or aloud "It's three forty PM." and "Today is Wednesday, December ninth, twenty twenty-six." Only the plain question is taken. One with a place or an event in it ("what time is it in Tokyo", "what time is the game") goes to the model as before.

Timers, alarms and the stopwatch are Zynkbot's own (since 2026-10-25). Nothing is handed to the phone's clock app: Zynkbot sets an exact alarm with Android, so a timer rings with the screen off, with the app closed, and after the phone has been asleep for an hour. When it goes off it says what it is ("Your ten-minute timer is done", "It's 7 30 AM. Your alarm.") and rings for 30 seconds unless you stop it. Each timer and alarm shows as a small chip above the message box with a Cancel button, and as a notification in the shade with a Cancel button. You can have several at once.

One-time permission. Android 12 and later let an app ring at an exact time only with your say-so, and Android 14 and later leave it off by default. The Voice page shows a row "Let Zynkbot run its own timers and alarms" with an Allow button until the switch is on; Allow opens Android's "Alarms & reminders" page for Zynkbot. Until it is on, timers and alarms go to the phone's clock app as they did before, and the spoken confirmation says so.

Timers. "Set a timer for ten minutes", "timer for ninety seconds", "five minute timer", "two and a half minutes". "Set a time for ten minutes" works too, because dictation often drops the r. "Stop timer" or "cancel timer" cancels it; with several running Zynkbot names them and you say "cancel the ten minute timer". "Check timer" says how much is left on each.

Alarms. "Set an alarm for 7 30 AM", "alarm at 6", "wake me up at 7 15", "set an alarm for eight fifteen". With AM or PM, or a 24-hour time such as 18 30, the time is taken as given. Without either, a time from 1 to 12 means the next one to come: "eight fifteen" said in the morning before 8:15 is 8:15 AM, said after it is 8:15 PM. Dictation's "four" for "for" ("set an alarm four eight fifteen") is understood, and if the app asks "AM or PM?", "set it for 8:15 PM" answers it. "Cancel alarm", "cancel the 7 30 alarm", "check alarms". If dictation hears "timer" for "alarm" ("set a timer for 7 30 AM"), a clock time after "timer" is still taken as an alarm.

Stopwatch. "Start stopwatch", "stop stopwatch" (keeps the time; "start stopwatch" again continues), "reset stopwatch", "check stopwatch" or "check stopwatch time".

When it rings. Tap the big orange Stop button that appears above the message box, or tap Stop on the notification. "Hey Zynk" cannot be heard over the ring (the phone's own alarm tone masks it), so stopping it is a tap. Left alone it stops after 30 seconds.

Punctuation from the cloud dictation ("Stop, stopwatch.", "7.30 a.m.") is handled.

With the permission off, and the clock app unable to take the command either, Zynkbot says "I couldn't reach the clock app to do that."

Using the Remember function ("Remember:"). Start a message with the word remember and a colon, then the fact, and Zynkbot saves exactly those words as a memory, with no rewording. This works spoken (hands-free or the mic button) and typed in the chat as "Remember: ...". Because the offline dictation engine often mishears the word "colon", these spellings are all accepted at the start of a message:

- remember colon
- remember colin
- remember collin
- remember cohen
- remember colan
- remember call and
- remember call in
- remember call on

Only a plain space or punctuation may follow the word. "Remember Cohen's birthday is in May" is treated as an ordinary sentence, and so is "remember colonial history". After saving, the model replies with one short confirmation of what was stored.

## 5. When it stays silent on purpose

Hands-free listening hears everything in the room, so Zynkbot has several checks that end a listen without a reply. In each case you hear the short close tone and nothing else.

- Fragments. A transcript of one word, or more than 60 words, is dropped. One word is noise; sixty words is a TV program.
- TV, radio, other people. Every hands-free transcript is sent to the model with a note that it may not be addressed to an assistant. The model is told to give no answer unless the text is plainly a question or a request, or it follows on from its last reply: a correction, a clarification, a comment on it, or an answer to what it asked. Other statements, narration, news, dialogue and anything said to another person get no answer. (The exception for words that follow on is new on 2026-12-09: until then a statement that carried on the conversation could be refused.) After that verdict nothing more is said. Until 2026-12-09 a fault made the phone say the words "no query" at that point.
- With the phone's own model: a question or a request, and nothing else (2026-12-09). The paragraph above is how a cloud model works. The model that runs on the phone cannot make that judgment: asked to, it stayed silent on nearly everything, plain questions included. So when the phone's own model is the one chosen, the app decides instead, by how your words begin. A question ("what can I use in place of butter"), a request ("tell me", "add milk to the list", "I need", "remind me", "remember") and a sentence that a kit which is on acts on ("we're out of milk", "I had two eggs for breakfast", "I made chili last night") are answered. Anything else gets the close tone and no reply, and that includes a remark that carries on from the last answer, such as "no, I meant soft boiled". Put it as a question or a request ("how long for soft boiled"), or, to talk something over, open Zynkbot and use the microphone button under the message box: nothing dictated there is ever refused. The Voice page says this in its "How It Works" list while the phone's own model is chosen.
- Quiet audio and no speech. A detection is ignored when the audio is quieter than -65 dBFS, or when a small speech detector (Silero VAD, running on the phone) heard no speech in the last two seconds. Loud TV sound still counts as speech; that is what the verifier below is for.
- The phone's own sound. While the phone plays audio (music, a video, Zynkbot's own chime or spoken reply) and for a moment after, detections are ignored, and the echo canceller is on while listening so the phone's own sound is not taken for your voice. Zynkbot does not wake over music playing on the phone.

Strict mode, which earlier betas switched on after repeated false triggers, is gone since beta 3; the checks above and the verifier below replace it.

The personal verifier. This is a small second check that runs after the wake word fires and asks: does this sound like the owner saying "Hey Zynk"? Each phone learns your voice through its own microphone, so teach each one once: a profile taught on one phone is kept on the others but not used there, because the same voice through a different microphone scored as a stranger (6 of 8 wakes rejected, 2026-11-26). Since 0.9.6 "Hey Zynk" answers nothing until the phone has one: switching the wake word on opens the teaching window, and the Voice page card "Teach Zynkbot your voice" says the same until it is done. Tap Start and say "Hey Zynk" twenty times with the TV off, waiting for the count between, moving about the room and varying how you say it (quick and slow, louder and softer, as it comes out when you mean it: the profile keeps more of your real wakes when the twenty are not all alike); each one chimes and counts, and only while the Voice page is open, so a television cannot fill the twenty while you are away (close the page and the count waits for you). From the tenth one the card shows a score, how often a profile built from the clips so far would know you on clips it did not train on; it needs 85. If the twenty come out below that, the card keeps them and asks for ten more (then ten more again) instead of starting over; "Teach again" is only for starting from nothing. The phone then trains the verifier from those clips against a built-in set of false triggers (television, noise) and any wakes you have tapped away, and keeps learning afterwards. A wake that is answered and that the profile recognized with confidence (a score of 0.80 or more) is kept as yours, and so is any wake that ran a timer, alarm or stopwatch command; a wake it accepted with less confidence is not used, so that someone else's voice cannot drift into your profile. The ones it misses are the ones it most needs, and there are two ways to give it those: if it ignores you and you open the app and ask within ten seconds, that wake is kept as yours; and, easier, when the phone hears "Hey Zynk" but does not take it for you, and the screen is on, the "Was that you?" card appears in the middle of the screen for ten seconds, without a sound. Yes keeps the wake as yours and Zynkbot starts listening; No files the sound as not you; left alone, the card goes away. It does not appear with the screen off or while the phone itself is playing sound. A profile built from fewer than forty of your recordings never files a rejected wake as "not you" by its score alone, because a young profile can be that wrong about its owner. Whatever the phone files as "not you" by itself is its own guess, so before it learns from its clips it looks at those guesses again with a second profile built from your recordings alone, and a guess that sounds like you is taken back out and teaches nothing (since 2026-12-09; until then a profile that was wrong about you grew surer of it, and a question that was not understood in a loud car filed your own "Hey Zynk" as not you). Only your own No on "Was that you?" is taken at its word. A wake the profile recognized with confidence is never filed as not you because nothing came of the turn. It enforces once its numbers are good enough (on held-out clips it keeps at least 17 in 20 of your own wakes and stops at least nine in ten of the false ones); if the twenty were not clear enough the card says so and offers "Teach again", which starts over with a fresh set of clips. Once it enforces, a later retrain never switches it off. A newer profile that passes the same test takes its place, so the profile follows your voice as it is now (since 2026-12-09; before that a newer profile had to match a score the old one got on an easier day, and on two phones none ever did, so every Yes on "Was that you?" was kept and taught nothing). Each phone is taught separately (since 2026-11-26): a profile fits the microphone that taught it, and one taught on another phone is ignored here, with the card saying so and offering Start. The profile goes into the cloud backup, so a reinstall of the same phone wakes to your voice without being taught again. Nothing of anyone's voice ships inside the app.

The clips. The phone saves a short audio clip (about 3 seconds) when the wake word fires, under the app's private storage in a folder called `wake_triggers`, labeled by whether the wake led to an answer or command. These clips are the verifier's training material. Once the verifier is enforcing, only the newest 20 trigger clips that are not yours keep their audio; of the older ones the phone keeps a small fingerprint each (a line of numbers, not sound), the newest 2,000. Of the recordings of you it keeps at most 200, about 15 MB: past that the oldest go first, and the ones you confirmed with Yes on "Was that you?" are kept longest, so the profile follows your voice as it is now. Nothing is uploaded; the clips stay on the phone and are deleted with the app.

Hands-free works without the verifier. The verifier only reduces misfires: it cannot make Zynkbot wake when the wake-word model itself did not fire.

A wake that the verifier rejects, or that is flagged by the checks above, ends with the short close tone and nothing spoken; Zynkbot does not announce the rejection.

## 6. Choosing the dictation engine

Dictation means turning your speech into text. Open System Controls, then the Voice page, and look under "Dictation Engine". The choice applies to both the mic button in the chat and hands-free "Hey Zynk". With the offline engine, the words appear in the message box as you speak; the box has Copy and Clear buttons while there is text in it. Tap the mic once to start and once to stop; a recording also stops by itself 60 seconds after the last new word, or after 3 minutes, and the words so far go into the box.

Offline, Vosk (the default). Runs on the phone. No internet needed and no audio leaves the device. It produces lowercase text with no punctuation, and numbers come out as words ("ten minutes"). Models understand requests fine without punctuation.

OpenAI (shown as "OpenAI Whisper" on the Voice page). Sends your speech to OpenAI's transcription model (gpt-4o-mini-transcribe) and gets text back with punctuation and capitals. It needs an OpenAI key entered under API keys in the app (the entry is named OPENAI_API_KEY). If the key is missing, hands-free quietly uses Vosk instead. Hands-free waits up to 8 seconds for you to start speaking, records until you pause for just over a second, and never records more than 30 seconds. A quiet voice, or one from across the room, is taken as well (since 2026-12-09): OpenAI's service listens to the same sound, and when it hears speech that the phone's own loudness check missed, the phone goes by the service and takes your words when the service says you have stopped. Before that such a sentence was dropped and nothing was answered. If the upload fails, that one listen falls back to Vosk. What OpenAI does with the audio is described in section 3.

## 7. Files and folders

Where Zynkbot keeps its data. Memories, conversations, settings and the knowledge base live in the app's private storage. Other apps cannot see it, and uninstalling Zynkbot deletes it.

**📖 KB: the Knowledge Base button.** Under the message box is a small button with an open book and the letters KB. KB is short for Knowledge Base, your own documents. Tap it once and it turns green and says "KB on": your next question is answered from your documents. Tap it again and it turns orange and says "KB Locked": every question is answered from your documents until you turn it off. Tap a third time and it is off. The Knowledge Base page shows the same button and these three steps at the top.

Knowledge Base. A knowledge base is a set of your own documents that Zynkbot can search when answering: text, Markdown, PDF, HTML, and Word documents (.docx and the older .doc). In the Knowledge Base manager, tap "Add files". The system file picker opens; you can select several files at once. Zynkbot copies each one into its private knowledge base folder and never changes the original. A file with the same name as an existing one is saved as "name (2)".

Indexing, and why it is needed. Adding a file only puts it in the folder. Before Zynkbot can talk about what is in it, it has to read the file and build its own searchable index of the contents, in its private database on the phone. That step is called indexing, and it is a button in the Knowledge Base manager. Until a file is indexed, Zynkbot cannot see what it says. Indexing runs on the phone and sends nothing anywhere; it can take a while for a long PDF. Then, when you ask a question with the KB button on, Zynkbot looks up the most relevant passages from the index and reads them before answering.

The Zynkbot model. On a fresh install, after the small required models, setup offers the Zynkbot model, Sophro: Qwen3-4B-Instruct-2507 tuned for memory, in a Q4_0 file, 2.4 GB, downloaded from Hugging Face. It runs on the phone with no cloud and no key. Download it on Wi-Fi and keep the app open; if the download is interrupted it continues where it stopped the next time, and the file is checked against its checksum before it is used. "Later" leaves a Download button on the Current Model page. The model needs about 3 GB of free memory while it runs; a phone from 2023 or later with 8 GB of RAM answers a first question in a thread in 10 to 20 seconds and later ones in under 10.

Web search. When a question needs something current, Zynkbot offers a search in a card with a query you can edit, and searches only when you tap it; hands-free it searches without asking. With a Claude, OpenAI, Grok or Mistral key the search runs through that provider's own search, on your key, and the answer lists the pages it used. With a local model it uses a Brave Search key or a search server address from Keys and servers, or DuckDuckGo without either. DuckDuckGo blocks a burst of searches from one network for a few minutes, and Zynkbot tells you when that happens rather than saying there were no results. To have Zynkbot read a particular page, put its address in your message; the page is fetched on the phone and answered from, no search involved. If a search fails because DuckDuckGo has blocked your network (it does that after several quick searches, and a mobile carrier's address can stay blocked for hours), Zynkbot runs that one search through a cloud provider you have a key for and says so at the start of the answer; with no key you see the block message and can try again later, or enter a free Brave Search key under Keys and servers.

The Zynkbot location. Zynkbot is a storage location on the phone: it appears as "Zynkbot" in the Files app's drawer and in any app's file picker, and Zynkbot is in every app's Share menu. A file saved or shared into it belongs to Zynkbot and shows up in the ZynkLink file list. Inside the app this folder is called **Files from this device**, and what a linked device shows you is listed as **Files from** that device's name, for example "Files from Dad's phone". Each device has its own folder and lets the other look into it. There is no one folder that two devices both hold. There is no permission to grant and no folder in Downloads any more (earlier betas used Downloads/ZynkbotShare; files Zynkbot owned there were moved over once).

Pictures put into the Zynkbot location do not appear in the gallery unless you accept the "add to gallery" offer after a download, which copies them into Pictures/Zynkbot.

## 8. Your other Zynkbot devices: sync, file sharing and ZChat

If you run Zynkbot on more than one device (another phone, a laptop), the devices can find each other on the same Wi-Fi and work together. This is included in the beta. Nothing in it uses the internet or any server; the devices talk to each other directly over an encrypted connection, and only devices you have paired are accepted.

Pairing. On one device, open System Controls (the **Settings** button beside Send; the ⚙️ button on a computer) and find ZynkSync; it shows that device's pairing code in the form address:code, for example 192.168.0.100:123456. On the other device, in the same panel, enter the address and the six-digit code and confirm. Pairing is done once per pair of devices.

ZynkSync. Once paired, memories, conversations and settings such as keys are copied between the devices in the background, so a fact you told the laptop is known to the phone. The sync was rebuilt in beta 4 around an outbox: each change is queued on the device that made it and delivered once to every paired device, in order, with nothing sent twice. A thread deleted on one device closes on the others. The thread you wrote to last is the current one on every device: a device you pick up lands in it, and one left open follows it once it has been quiet for 45 seconds, never while you are typing. If a pairing code is wrong, the app says so. Please report anything that does not arrive.

ZynkLink. Each device lets the devices linked to it look into a folder of its files, and you save from there what you want. The ZynkLink page lists this phone's own folder as "Files from this device (files you download go here too)" and each linked device's as "Files from" its name. On the phone, files you save from another device land in the Zynkbot location (section 7). A file received into the knowledge base is indexed on arrival; the Knowledge Base page shows "Indexing n / N" while that runs. New files on a linked device appear at the next Refresh, which shows what it found.

ZChat. A private text chat between two of your devices, or between two people who have linked their devices. For your own synced devices, open the ZynkSync page and tap the Chat button next to the device; for a device linked by code, the ZynkLink menu has the Chat entry. Messages are stored on the two devices and nowhere else. A message is sent the moment you tap send; if the other device is off or away, it is kept and delivered the next time the two devices sync. The chat window can be left open while the other device types.

## 9. Memory

How memories are made (since beta 5). Your message is not stored as a memory. After each reply, Zynkbot takes the personal facts out of what you said, up to three per message, and stores each as its own memory in the third person with a title and, when you said one, the day it happened. What you actually said is kept with the facts: the Memory Manager groups the facts from one message under "What I said", with the day above; tap the quote to read the whole message, and it is editable from any of its facts. "Remember:" still stores your words exactly. Translate, rewrite, reprint and proofread requests store nothing. The work happens in the background, in order, and finishes after a restart if it was interrupted; with the on-device model a new memory can take a few minutes to appear.

Memory Manager. The Memory Manager lists every memory. On a phone it is the first row of System Controls (tap **Settings** beside Send); on a computer it also has a button on the main page. You can edit, delete or add memories there. A "Remembered on request" checkbox above the list shows only the memories you stored with "Remember:".

Passing facts expire. A parking level, an errand, a trip, how this week is going: a fact like that leaves recall two weeks after its day. It stays in the Memory Manager tagged EXPIRED, with a Keep button that makes it permanent. A memory replaced by a newer one is tagged REPLACED, with "Undo replacement". A plan you told a check-in question was done is tagged DONE; open it and tap "Not done after all" if that was wrong.

Memory cards. When a new fact contradicts a stored one, or looks like an update to it, Zynkbot asks on a card: which is right, or "Is this an update?". The card waits until you answer: it shows on the next open or return to the app, and if the app is off screen the phone posts a notification "Zynkbot has a question about a memory". Tap it to answer.

Check-in questions (experimental). About once a day, when you open the app, Zynkbot may ask whether something you said you would do actually happened, quoting your words. Done keeps it as history, Not yet keeps it two more weeks, Never mind deletes it. Turn it off under System Controls → Experimental.

About me. In the Memory Manager, tap "About me". It builds a report from the memories on this phone, in these sections:

- You asked me to remember: everything stored with "Remember:", newest first, 20 at a time with a Show more button (only memories stored from this version on; older ones carry no mark)
- Timeline, by when it happened
- Categories
- Tags
- People, places and things
- Belief changes
- Kitchen (shown only if there are any)
- Heard hands-free (shown only if there are any)
- Tone
- Most recent memories

Each memory title in the report is a link. Tap it to open that memory to edit or delete it; closing it returns you to the report. Tapping a tag filters the memory list by that tag.

Heard hands-free. Memories that came from a "Hey Zynk" exchange are marked separately and listed in this section, so you can check what the phone picked up when you were not looking at it. Only the last 30 are shown.

### Your to-do list

The **✅ To-do** button above the message box is there from the first day. Say "Hey Zynk, add call the dentist to my to-do list", or "remind me to renew my passport", and the task goes on the list at once; those plain forms, and "don't let me forget to", are done by the app itself without asking the model, so they are instant and the same every time. When it is done, say so: "I called the dentist". Ask "what's on my to-do list?" and Zynkbot reads it. Tap the button to see the list: check a task when it is done, and it moves to **Done**, where **Put back** returns it. The ✕ takes a task off; it stays under **Taken off the list** for a week in case that was a mistake. The list is the same on every device you have paired. Things to buy belong on the Grocery list.

**A task with a time reminds you.** Say "remind me to walk at 1 pm today", or type "walk at 1 pm" into the list, and the task is "Walk" with its time shown under it. At that time the phone rings the way a Zynkbot alarm does and shows **Reminder: Walk** with a Stop button, over the lock screen too; a notice stays in the shade afterwards in case you missed it. "Tomorrow at 9", "on Friday at noon" and "in 20 minutes" work as well. A day with no clock time ("on Friday") sets no reminder. Check the task, take it off, or tap **Clear time**, and the reminder is gone. A task you add on one device reminds you on your other paired devices too, a minute or so after they sync; a computer only rings while Zynkbot is open on it. Stop the ring on one device and it stops on the others that can be reached at that moment; the notice stays on each so nothing is missed. For a reminder to ring on the minute the phone needs "Alarms & reminders" allowed for Zynkbot, the same permission its alarms use; without it the reminder still comes, possibly a few minutes late. If you do not want the To-do list, switch it off under System Controls, Kits.

**A task can come back.** Say how often and at what time: "remind me every Friday at nine to write the blog post", "remind me to take my pills every day at 8 am", or type "walk the dog every weekday at 7:30 am" into the list. It is one task, with "every Friday at 9:00 AM" shown under it, and it rings at each of those times on every device you have paired. When you have done it, check it or say so: it moves to **Comes back** and returns to the list by itself at its next time. If you check it before it rings, it skips that ring. A week you miss is not piled up: there is still one task, and it rings again the next week. To end the repeat and keep the task, tap **Stop repeating**; the ✕ takes the task off the list. Nine o'clock stays nine o'clock when the clocks change. Zynkbot repeats by the day or by days of the week, at one time of day: "every day", "every morning", "every night", "every weekday", "every weekend", "every Monday and Thursday". It also repeats every other week ("every other Friday at nine"; the list shows which Friday comes next), every month on a day ("on the 1st of every month at nine", "every month on the last day at four"), and every year on a date ("every year on March 3 at nine"). A month too short for its day rings on its last day. An hour said with no morning or afternoon is taken the likely way, seven to eleven as the morning and one to six as the afternoon; say "am", "pm" or "every night at 9" to be sure. It does not repeat every so many days or months ("every three months"), on "the first Monday of every month", or several times a day: ask for one of those, or for a month or a year with no day named, and the task goes on the list with no reminder, and Zynkbot tells you so. With no clock time ("call mom every Sunday") it is a plain task.

**The reminder form.** You do not have to say it. In the To-do list tap **New reminder** and fill in what you want: what to be reminded of, the day and the time, and under **Repeat** how often it comes back (does not repeat, every day, every week on the days you tap, every other week, every month on that day of the month, or every year on that date). Two more boxes are yours to use or leave empty. **Notes** are shown under the task and on the alarm when it rings. **What it says aloud when it rings** is the sentence Zynkbot speaks in place of "Reminder:" and the task's name: "Time for your evening pills", say. Tap **Save reminder**. To change a reminder later, or to make a task repeat again after you stopped it, tap the pencil beside the task: the same form opens with what the task holds. Reminders made by voice and reminders made in the form are the same thing, and either can be changed the other way.

### Kits: a grocery list by voice

A kit gives the memory a job. Open System Controls, tap Kits, and check Grocery; it asks which store you shop at and that is all. From then on, "Hey Zynk, we're out of milk" or a typed "add bananas and dish soap" puts the item on the list, and Zynkbot answers with one line, "Added milk to your grocery list". "Hey Zynk, got the eggs" checks one off. In the store, tap the **My list** button above the message box: the list window shows what is still needed, grouped by section, with a checkbox each; check each thing as it goes in your cart and it moves to "In the cart" (uncheck it there to put it back), then tap **Done shopping** when you have paid, which marks the cart as bought; if you forget, Zynkbot asks "Did you finish shopping?" the next day; a line at the top adds something you just remembered; "Bought before" underneath shows what you have bought and when, with a + to put it back on. Items are memories, so a list made on the phone is on the desktop too, and "Forget everything from this kit" on the Kits page clears it everywhere. The Kitchen kit, the first paid kit (free while Zynkbot is in beta), asks three checklists when it goes on, what is in your cupboard, fridge and spice rack, and from then on counts what you buy on the Grocery list as in the kitchen and what you say you are out of as gone. Tap the **Kitchen** button above the message box: your kitchen opens, one list of everything in it under the line "Check to add to your Grocery list": check a box when you run out and the item goes on the Grocery list, uncheck it if you have it after all, and it unchecks by itself once you buy it and tap Done shopping; the ✕ beside an item removes it from your kitchen for good, and you can add anything the lists missed; **What can I make tonight?** is at the bottom, which suggests from what you have, within your way of eating, and names what is missing. Give it a recipe and ask for it keto or for two.

**Some kits and snap-ins are paid, and none of them is needed to use Zynkbot.** Memory, sync, voice, the knowledge base and everything else in this guide are free, and so are the To-do list and the Grocery kit. A paid kit or snap-in is an extra: the app says what it is for and what it costs before you switch it on, and the money pays for the work on Zynkbot.

**How many.** To get two of something, say or type the number with it: "add 2 Powerade zero", or "2 Powerade zero" in the list's own box. In the list each item has a **+**; tap it for one more, and a **−** appears to take one back. The item then reads "Powerade zero ×2". Things that run out in the Kitchen window go on the list as one; set how many on the list.

**Running low.** Something you still have can go on the list without the kitchen counting it as gone (since 2026-12-09). Say so when you add it: "add peanut butter, I'm running low", "put milk on the list, we're almost out", "I have olive oil but add it anyway". The list shows "running low" beside it, and with the Kitchen kit on Zynkbot is told you still have some. Something the Kitchen kit holds (checked in its cupboard, fridge or spice list, counted in its freezer, or bought in the last two weeks) is marked the same way when you add it without saying either way. "We're out of eggs", "the milk went bad" and "we don't have any rice" mean it is gone. Buying it, or taking it off the list, clears the mark.

**This week.** The first section of the Kitchen is the week ahead: today and the seven days after it. Tap **Plan my week** and Zynkbot fills the days with one dinner each, from the dishes you liked first and then from what is in your kitchen. The plan appears in the window, a day at a time. Type over any day to change it, or type a dish on an empty day. When you cook one, tap **Made it** and it moves to Meals you made. "What's for dinner tonight?" is answered from the plan.

**Leftovers.** A dish you made counts as food in the fridge for four days, and the week plan and "what can I make" use it. Under the dish, **Leftovers, clears Thursday** is a tap: keep them ten more days, keep them until you say, finished, or **Froze it**, which asks how many portions and moves the dish into the freezer. Saying "we finished the brisket" does the same as Finished. A dish with no leftovers counted, an older one, says **Leftovers?** instead: tap it to say there are some.

**The freezer.** Its own list in the Kitchen, and the one where each thing has a count, with − and + beside it: "hamburger (1 lb) ×6", "chili ×3". Type "3 chilis" in its box to add three. By voice: "put six pounds of hamburger in the freezer", "I took a chili out of the freezer" (it says how many are left), "I froze the rest of the chili", "no more chili in the freezer". Zynkbot is told the counts, so when you do not feel like cooking it can point at what is frozen.

**Meals you made.** After you cook, open the Kitchen. **Meals you made** is the second section: tap its heading to open it, type the dish and tap Add. A note you type under a dish has a **Save** button beside it, which says "Saved" once it is kept. Every section of the Kitchen opens and closes with a tap on its heading; every section is closed each time you open the Kitchen, the lists' headings saying how many things they hold and how many are on the Grocery list. The next time you open the Kitchen its first line asks "Last time: chili. How did it go?" Tap **Good**, **OK** or **Not again**, and then write anything you would change next time, such as "less paprika", or tap Nothing to change. Zynkbot uses the answers: it stops suggesting a dish you would not make again, and when you say "I'm making chili again" it reminds you of your note. Every dish stays in the section, where you can change the answer or the note, or take the dish off with the ✕.

**Recipes.** When Zynkbot gives you a recipe you want to keep, say or type "save that as a recipe". The app keeps that reply word for word and answers with the name it went under, for example "Saved as a recipe: Chili. It is in your Kitchen, under Recipes." To name it yourself, say "save that as a recipe called Sunday chili", or say "call it Sunday chili" right after. If the recipe was a while back in the conversation, name the dish: "save the chili recipe". When Zynkbot finds no recipe to save it says so, and nothing is saved. In the Kitchen, **Recipes** is the section after Meals you made: tap a name to read the recipe, **Change** to rename it or fix its text, **Remove** to delete it, and **Add a recipe** to paste or type one of your own. "Show me the chili recipe" reads it back exactly as saved, and "what recipes do I have?" lists them. Name a recipe in a question, "how long does the chili simmer?", and Zynkbot answers from what you saved; ask about your recipes by that word, "which of my recipes uses salmon?", and it is told their names. With a cloud model it also suggests one of them when you ask what to make and you have what it needs. A dish under Meals you made that has a recipe shows a **Recipe** link. With a cloud model you can save several at once, "save both recipes"; with the model on the phone, save them one at a time.

### The Scanner kit: what is this package?

Switch on **Scanner** under Kits and a **Scan** button joins the row above the message box. Tap it, tap **Scan a barcode**, and point the phone at the bars on a package. The page shows what it is and, for food, the calories, carbs, fiber, protein and fat in one serving. **Add to the Grocery list** puts it on your list under the name shown, which you can change first. With the Diet snap-in on, **Add to the Food log** logs what you ate of it.

The barcode's number is looked up at Open Food Facts, a free public database of packaged food from most countries, so a jar bought abroad is usually there. It is a food database: soap, batteries and most other things are not in it. When it does not have a barcode, type what the thing is. Zynkbot keeps that name on your devices, and the next scan of that barcode is answered from the phone with nothing sent.

What a scan sends: the barcode number and, as every internet request does, your internet address. Nothing else, and nothing at any other time. The camera's picture is read inside Zynkbot and is never saved or sent. On a computer there is no camera, so the page has a box for the number printed under the bars.

The Scanner kit is a paid kit, bought once, after 7 free days; the app shows its price. It comes free, for good, with the Diet snap-in.

### Before you buy: the description page

A paid kit or snap-in that you have not bought, and that is off, shows no switch. Tap its card and a page opens: what it does, how you use it, any bonus, what it costs, and the button that turns it on (free in the beta, and for 7 days after it). When the store is open the same page has the link to buy it and the box for the code. Once it is on, or bought, the card is the kit itself, with its switch and its links; **About and price** under it opens the page again.

### Threads name themselves

After three exchanges a thread gets a title of a few words, written by the model on your phone, never a cloud one, and the title is rewritten every six exchanges as the subject moves. Tap **Name it** beside the title to do it now. A title you typed yourself is never changed.

### Finding a word in a conversation

Open **History** and type a word or a phrase in the box at the top. The conversation on screen is listed first, under "Current thread", then every other conversation that holds the text, each with the number of messages it was found in. Tap one: it opens at the newest of those messages with the text marked, and a bar at the foot shows "1 of 7" with an arrow up to the older ones, an arrow down to the newer ones, and an X that clears the marking. The words are looked for as typed, as one phrase.

### A sealed copy of a conversation

Open a conversation in History and scroll to its foot: **Export a sealed copy** makes a file with the text of that conversation and a seal. On the phone the file goes straight to the share sheet, and you choose where it goes: an email, the Files app, a messenger. Zynkbot keeps no copy of the file and sends it nowhere itself.

What the seal shows: that nothing in the file has been changed since you sealed it, and which device sealed it. What it does not show: when it was sealed, beyond what the phone's own clock said, and it says nothing about the conversation before the moment you sealed it. A sealed copy exists only because you made one. **Check a sealed copy**, under the same button, opens a file you pick and says whether it is unchanged and whether this device sealed it; any copy of Zynkbot can check a seal.

### Pictures in a conversation

Tap the paper clip to attach a picture from the gallery, or the camera to take one, and send it with your question to a cloud model that reads pictures. The picture stays in the message: tap it to see it large, hold it to save it to the gallery.

Since 2026-12-09 the pictures of your five most recent threads are kept on the phone. Close the app, come back to the thread the next day from History, and the picture is still under its message. Ask about it again in the app, typed or with the microphone, in words that name it, such as "look at that photo again" or "what does the screenshot say?", and it goes to the model again, however many messages have passed. Asked with "Hey Zynk" the model has only its one-line note about the picture, not the picture. A picture is kept only on the device you sent it from: your other devices show the model's one-line note about it and not the picture, and it is in no backup and no memory. When a thread is no longer one of the five you wrote to last, its pictures are removed from the phone and cannot be brought back, so hold a picture to save it to the gallery if you want to keep it. Deleting a thread removes its pictures at once.

**Keeping what a picture shows.** Send the picture with words that ask for it: "Save this", "Remember this for me", "Please keep these details". Zynkbot then reads the picture and stores what it shows about you as memories, with the names, addresses, dates and numbers as written: a business card, an appointment reminder, your company's registration page. It tells you it is being saved, and you find the result in the Memory Manager, where you can change or delete it. Without such a word nothing a picture shows goes into memory: a letter you only ask about is read for the answer and that is all. The picture itself is still in no memory; only the facts read from it are.

### The Kits button

The kits and snap-ins that are on are behind one button, **Kits**, under Send, beside Quick. Tap it and your kits rise above it in a column, one row each: My list, Kitchen, Diet, To-do, Scanner. Tap one and it opens, and the buttons go away. A kit with several ready-made messages shows them there, with a way back. Until 11 December it was a small button inside the message box, and on the desktop it still is.

### The Diet snap-in: a food log by voice

Open System Controls, tap Snap-ins, check Diet and give it your goals: a way of eating if you follow one, and daily numbers such as 2,500 calories or 25 grams of carbs. Leave any of them empty. From then on say what you ate and how much, "Hey Zynk, I had two eggs, three slices of bacon and a cup of hash browns for breakfast", and Zynkbot logs each food and answers with the day so far against your goals. Say the amount when it matters: without one, a usual serving is counted (one egg, one slice, one cup). The calories, carbs, protein and fat come from the USDA food table inside the app, not from the AI, and nothing is sent anywhere to look them up.

The **Diet** button above the message box opens the Food log: the day as bars against your goals, what you ate by meal, and the last seven days. Tap any entry to change the amount, pick a different food, type the numbers from a package, or remove it. Numbers you type, or a food you pick by hand, are kept: the next time you log that food your numbers are used, scaled to the amount, and the entry says "your numbers". "Forget my numbers for this food" under the entry goes back to the food table.

You can correct the log by voice as well: "I didn't have the hash browns after all" or "take the toast off my food log" removes the entry, and "actually it was half a cup of hash browns" changes the amount. Zynkbot says what it changed and where the day stands. Calories can be put right the same way: "it was 600, not 1200" changes the entry that says 1,200, and "change the turkey sandwich to 400 calories" changes that one; nothing is added, and your number is kept for the next time you log that food. A correction can share a message with something new: "the bowl of chili is about 600 calories and I'm also having a cup of yogurt" changes the chili and logs the yogurt.

Net carbs. On keto or low carb the number that counts is carbohydrate with the fiber taken off. When your way of eating says keto, low carb, Atkins or carnivore, the log counts net carbs by itself: the bar reads "Net carbs", each entry shows its net figure, and a line under the bars shows the sum, for example "11.2 g carbs less 5.1 g fiber is 6.1 g". The checkbox "Count net carbs" in your goals turns it on or off for any way of eating. Fiber for the day has a line of its own either way. With net carbs on, a carb number you type for an entry is taken as the net figure.

Brands and packaged foods. The food table inside the app does not know brands. At the bottom of the Food log is a checkbox, **Look up packaged foods online**, off until you check it. With it on, a food the table does not know ("Hormel chili") is looked up at Open Food Facts, a free public food database kept by a non-profit, at the moment you log it. You can also tap an entry and then **Look up online**, type the name with the brand, or the number printed under the barcode, press Search and pick the right product. What a lookup sends: the food's name or barcode number, and your internet address, which every internet request carries. Nothing else is sent: no account, no name, none of the rest of your log, and nothing at any other time. If you would rather Open Food Facts not see your internet address, turn on a VPN before you look something up. Volunteers type those numbers in and some are wrong, so a looked-up entry says what it was looked up as ("Looked up online as Hormel Chili with Beans, 494 g. If that is not what you ate, tap to pick another."); compare it with the label on the package you ate from, and change the numbers or pick another product if they disagree. A product you looked up once is kept for that food, so the next time you log it nothing is sent. An amount such as "2" counts two of the package's servings; "6 oz" counts the weight.

Restaurant meals and other dishes the table only guesses at. If you are talking to a cloud model, Zynkbot asks it what the meal holds and counts the answer right away. The reply says it is an estimate and who made it, and the Food log shows the same under the entry: tap the entry to change the numbers. Only the name of the food and the amount are sent. An estimate is given even when a packaged product online shares the dish's name (since 2026-12-09): with **Look up packaged foods online** checked, the entry then says a product online also matches, and tapping it lets you use a label's numbers instead.

With the model on your phone nothing is sent, so there is nobody to ask. A dish the table can match only in part is then logged with no numbers (since 2026-12-09): fish and chips, which the table knows only as potato chips, or a salmon rice bowl, which it knows only as plain salmon. The reply says so, written and spoken: "Logged 1 fish and chips with no numbers. Tap it in the food log to fill them in." The Food log says above the list that the day's totals leave the entry out. A made dish the table has by its name (a bowl of chili, a turkey sandwich) keeps a typical recipe's numbers and says "Check this", and numbers you gave for a food before are always used.

Home cooking. A dish the food table does not have, such as a family recipe, used to be logged with no numbers. If you are talking to a cloud model, Zynkbot now asks it what a portion holds and shows you the answer in a pop-up: the calories, the carbs, fiber, protein and fat, and what the model assumed about the dish. Tap **Use these numbers** to count them, or **No thanks** to leave the entry as it is. It is an estimate, not a label, and you can change the numbers in the Food log at any time. Numbers you approve are used the next time you log the same dish. If you use the model on your phone, nothing is sent anywhere unless you open the entry in the Food log and tap **Ask a cloud model for an estimate**.

Scanning a barcode. With the lookup checked, the phone's Food log has **Scan a barcode** under the box at the top. Tap it, allow the camera the first time, and point the phone at the barcode on the package: the scanner closes by itself when it has read the number. The product is shown with what one serving comes to; type how many servings you had (or a weight) and tap **Add to the log**. The camera's picture is read inside Zynkbot by its own scanner. It is not saved and it is not sent anywhere; only the number under the barcode is looked up, the same as if you had typed it. On a computer there is no scanner: type the number under the barcode into "Look up online".

If the scanner closes and the card says Open Food Facts does not have the barcode, compare the number on the card with the number under the bars. The same number means the product is not in their database yet: type its name instead. You can also type the number under a barcode straight into the box at the top and tap Add.

Which product? When you name a brand ("Campbell's beef stew"), the app picks the product by itself and says what it picked. With no brand ("bone broth") it logs the food without numbers and the entry says "Several products online match. Tap to choose." With the lookup off, such an entry shows **Look this up online?**, which says what a lookup sends and turns it on if you agree.

**Moving an entry to another meal.** Tap the entry, choose the meal in the panel that opens, and tap Save. A food logged in the afternoon lands under Snack; this is how you put it under Breakfast.

**Favorites.** A food you expect to have again can be kept: tap its entry, then **☆ Add to favorites**. It appears in a **★ Favorites** list under the box where you type, with an **Add** button that logs it for the day shown, with the same numbers as when you kept it. A favorite is not part of the log, so removing the entry leaves it. That is how you look a dish up, decide not to order it, and still have it for next time. **Forget** takes it off the list. The list is closed each time you open the Food log; tap **★ Favorites** to open it.

**My foods**, near the bottom of the Food log, lists every food the app keeps something for: numbers you typed, another food you picked from the table, or a product you picked online. **Forget** beside one sends that food back to the food table. "Forget my numbers for this food" on an entry does the same and puts that entry back to the table's numbers at once.

**Progress** opens a page of its own: the last thirty days as bars against your calorie goal, how many days you logged, and your averages on those days. **Weight is optional.** Nothing asks for it. If you want it, type today's weight there when you like; with two or more, a line is drawn. **Save the log as a file** writes the whole food log as a spreadsheet file into the folder the Files app shows as "Zynkbot" (on a computer, the Zynkbot folder in Documents). Nothing is sent: hand it to your doctor or dietitian yourself.

Why the lookup is off until you check it: what a person looks up can say something about them, a way of eating or a health condition for example. That is also why a lookup carries nothing but the food's name or barcode number.

By voice, the phone says what was logged and where the day stands: "Logged 2 eggs and 1 cup broccoli, 186 calories. Today so far: 1,600 of 2,500 calories and 91 of 35 grams of net carbs." The longer line with each food's numbers is in the thread.

Two sentences the app catches by itself (2026-12-06), so they work even when the on-device model fumbles them: "we're out of chicken" always puts chicken on the Grocery list when that kit is on, and so do "the chicken went bad", "the milk has spoiled" and "I threw out the lettuce"; and "I didn't have the hash browns" always takes hash browns out of today's food log when they are in it. And with the phone's own model, "what's on my grocery list" is read out by the app itself (2026-12-09), as "what's on my to-do list" always was, because that model sometimes read out items that were not on the list. It works for the whole list asked plainly: "what's on my grocery list", "read me the shopping list", "what do I need to buy".

Saving a reply as a document. Under every reply, beside Copy, is Save. It keeps the reply as a file in the Zynkbot location (section 7), named from the reply's first heading or first words. You can also say or type "save that as a document called Outreach plan", and Zynkbot keeps the reply before it under that name. Or ask for both in one sentence: "make a list of those sites and save it as a document called Outreach plan". The file stays on the phone. To have Zynkbot answer from it later, add it in the Knowledge Base.

The Snap-ins page has two headings. Personal holds the snap-ins for your own life; Diet is the first. Professional holds workspaces for one kind of work, all still planned.

Food log entries do not appear in the Memory Manager or in Recent Memories; they live in the Food log window. "Forget everything from this snap-in" on the Snap-ins page deletes them, with the numbers kept for your foods. "Check this" under an entry means the app was not sure which food you meant, or the food is a made dish (a turkey sandwich, a bowl of chili, a soup), whose numbers are a typical recipe's and not yours. A bowl of chili, stew or soup is counted as a cup and a half; "a large bowl" is half as much again, "a small bowl" about two thirds. A dish the app has no typical numbers for (a chicken salad, a casserole) is logged with no numbers and says so, in place of the numbers of one ingredient; tell it the calories or type them into the entry. "No numbers yet" means the food is not in the table, or the table could match only part of the dish and there was no cloud model to ask. The entry counts as zero until you type its numbers, and the Food log says so above the list. You can also say the numbers: "I had a protein bar, 200 calories and 20 grams of protein".

Diet is a paid snap-in. Like every paid kit and snap-in it is free for 7 days from the day you first switch it on, with no card and no account, and free for as long as Zynkbot is in beta. When the free days are over it switches off and keeps what you logged.

Diet works on its own. With the Kitchen kit on as well, "What can I make tonight?" suggests dinners that fit what is left of your day.

## 10. Reporting a problem

Two places: the "⚑ Report" button in the sidebar, and a small "⚑ Report" link under any reply from Zynkbot. The second one starts the report with the first 300 characters of that reply.

What a report contains. Everything is built on the phone from the app's own state:

- Zynkbot version and build number
- Platform and, on Android, the phone maker, model and Android version (nothing that identifies you)
- The model backend in use (for example which provider)
- Your description of what happened
- **The last ten exchanges of the current conversation, only if you check the box.** Uncheck it and the report contains no conversation: the log lines that would quote your message or the model's reply are blanked out too. You can still report the problem.
- **Nothing of your memories, checked or not.** The log lines that would show a memory's title, a snippet of one or the reason two were linked are blanked out in every report (since 2026-12-09; before that, checking the box let them through).
- The last 300 lines of Zynkbot's own log, read from the log file it keeps on the phone (`logs/zynkbot.log` in the app's private storage, which reaches back days), and, if you check "Include the Hey Zynk log", the hands-free listener's own log too

What is masked. Even when you include the conversation, it is masked before it is shown to you. Before anything is shown, the log and the conversation text are scanned and the following are replaced with "[redacted]": provider API keys (such as keys beginning with sk-), any KEY=value, SECRET, TOKEN, PASSWORD or PASSPHRASE pairs, bearer tokens, long hexadecimal strings (including the backup key), long base64 strings, and ZynkSync pairing codes.

Nothing is sent automatically. The report is a block of text on your screen. Read it, then tap "Share as a file": the phone's share sheet opens and you send the file where you like, to an email or into the Files app. Zynkbot keeps no copy of the file. "Copy report" still puts the text on the clipboard for pasting. The "Open GitHub issues" button opens https://github.com/MSkill1/zynkbot/issues/new in your browser, where the file can be attached to a new issue.

## 11. Known limits in this beta

- ZynkSync was rebuilt in beta 4. If a memory or a thread does not arrive on a paired device, report it; it is not a known problem any more.
- The wake word can fire on a loud TV or radio nearby. Loudness cannot tell your voice from the TV at room distance; that is what the verifier and the back-off in section 5 are for. Expect some misfires with a TV on.
- The chime, the close tone and spoken replies all use the phone's media volume, the same slider as music and videos. If replies are too quiet, turn up media volume.
- Hands-free replies in the app are always spoken. The "Speak replies in the app" switch only affects replies to typed or mic-button messages, and that uses OpenAI's voice, so it needs the OpenAI key. The 🔊 button under each reply reads that one reply the same way. You choose that voice on the Voice page, under "Voice for reading aloud": nine voices, and "Hear it" plays a sentence in the one chosen. The text that is read goes to OpenAI. Hands-free replies do not use it: they are spoken by the phone's own speech engine, the one set in Android's settings under Text-to-speech output, and stay on the phone. The buttons under a message are symbols without words: copy, save as a document, regenerate, report a problem, read aloud, and on your own message copy and edit. Hold one for a moment to see its name.

## 12. Privacy notes

- Stays on the phone: memories, conversation history, the pictures of your five most recent threads, the knowledge base, settings, API keys, wake-word audio clips, and all speech recognition when the offline engine is selected.
- Deleted for good: a conversation or memory you delete is overwritten in the database file at that moment, not left in free space until the file is compacted.
- Leaves the phone: your messages and relevant memories go to whichever model provider you configured under API keys, and only when you ask a question. Hands-free questions are sent the same way.
- Leaves the phone if you choose Whisper: the audio of each dictation goes to OpenAI.
- Leaves the phone if you use "Push keys": your API keys and the memory backup key are sent to your own paired Zynkbot devices on the local network, and nowhere else.
- Never sent by the app on its own: problem reports, logs, or the wake-word clips. A problem report goes to ContainAI only when you press **Send to ContainAI** in Report a problem.
