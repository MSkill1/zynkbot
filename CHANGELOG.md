# Changelog

This file documents notable changes to Zynkbot from the initial public release forward.

For the full commit history, see [GitHub](https://github.com/MSkill1/zynkbot/commits/main).

---

## Unreleased <!-- branch v1 -->

### Added
- **Paid kits and snap-ins are free for 7 days (Matt, 2026-12-06).** The days run from the first time you switch one on. No card and no account; the start day travels to your other paired devices, so there is one trial, not one per device. The row says "Free trial: 3 days left"; when the days are over the kit or snap-in switches off, keeps what it held, and its tick opens the box for a purchase code. While Zynkbot is in beta everything paid stays free and no trial day is counted.
- **Diet snap-in, first cut: a food log by voice with the day against your own goals (Matt, 2026-12-06).** Tick Diet on the Snap-ins page, set goals (a way of eating, daily calories, carbs, protein, fat), and say what you ate. Each food is logged for its day and meal with numbers the app looks up in the USDA food table inside it (7,793 foods); the AI never supplies them and nothing is looked up online. The reply ends with what was logged and the day so far against the goals. The Food log window shows the day as bars, the entries by meal, the last seven days and the goals; an entry can be given another amount, another food or numbers from a package. Works without the Kitchen kit; with both on, dinner ideas keep to what is left of the day. The app checks every food log line the AI writes before anything is saved: a question logs nothing, a food the message does not name is not logged, and numbers count only when you gave them. Barcodes and an online lookup come in a second pass.
- **The phone keeps at most 200 recordings of your "Hey Zynk" (Matt, 2026-12-06).** There was no limit, so the folder grew by roughly 200 MB a year of daily use and a year-old recording counted as much as last week's. Past 200 (about 15 MB) the oldest go first; the ones you confirmed with Yes on "Was that you?" are kept longest.
- **"Was that you?" when the phone is unsure about a "Hey Zynk" (Matt, 2026-12-06).** If the voice check rejects a wake and the screen is on, a card appears in the middle of the screen for ten seconds, silently, with a green Yes and a red No. Yes keeps that recording as yours, so the profile learns from the very try it missed, and starts listening at once. No dismisses it at once and keeps the sound as an example of what is not you. It is not shown with the screen off, while the phone is playing sound, or during a turn. A voice profile built from fewer than forty recordings no longer files a low-scoring wake as "not you" by itself: the Pixel's young profile had scored its owner that low and was learning against him. The Voice page says so in four places (the page's opening card, the "How It Works" steps, the line shown once teaching is done, and the page shown before teaching), the Android guide has a section on it, and the features page gains a "Hey Zynk" section.
- **Grocery and Kitchen work as one list with one meaning per tap (Matt, 2026-12-06).** The Kitchen window is now a list of everything in your kitchen, laid out in columns, under the line "Check to add to your Grocery list": a checked box means you are out and the item is on the Grocery list, unchecking takes it off again, and a small ✕ removes an item from the kitchen for good. On the Grocery list a tick in the store moves an item to "In the cart" (untick to put it back) and **Done shopping** marks the cart as bought, which is when the Kitchen window counts it as in the kitchen and unchecks it. A cart left over to the next day brings up "Did you finish shopping?"; nothing is marked bought until you answer. "Usual items" is now "Bought before"; "Got today" and the Kitchen window's separate "Out" section are gone. Before this a checked box meant "I have it" in one window and "bought" in the other, and unticking meant something different in each.
- **Grocery and Kitchen explain themselves, and a removed item can be cleared (Matt, 2026-12-06).** Both windows open with a "What is this?" card: how the list and its ticks work, and that the Kitchen kit reads the Grocery list (a tick counts as in the kitchen for two weeks, what is still on the list counts as out, a tick in either window shows in the other). Rows under "Taken off the list" get an ✕ that forgets the item for good, beside "Put back".
- **About says which version you have.** The top of the About page reads "Zynkbot version 0.9.7-beta2 (build ...)". Before this the app showed its version nowhere, so a tester could not tell which build was installed.
- **Teaching your voice shows a score and never starts over (Matt, 2026-12-05).** From the tenth "Hey Zynk" the Voice page shows how well a profile built so far would know you ("knows you 72%"), updated after every one, so you can hear what helps. When the twenty are in and the profile is not sure enough yet, the page keeps them and asks for ten more instead of throwing them away. The bar to enforce is now 17 of 20 of your own wakes kept (85%) with 90% of other sounds stopped; it was 90 and 90, which cost Matt three rounds of twenty in one afternoon on a profile that scored 85 and 95. Every phone re-checks its stored profile against the new bar once, so a profile that was log-only under the old bar starts enforcing on install.
- **Quick window: Ask or Fix the text (Matt, 2026-12-04).** A switch at the top of the Quick window. Fix the text sends the box in Editing mode, so a message bound for somewhere else comes back with its grammar, spelling and clarity fixed and nothing else, ready to copy, without switching the open conversation into Editing mode and back (Matt: it kept breaking the flow of the thread). Nothing is remembered about you from it. The choice is kept between opens. Editing stays in the conversation's mode menu for longer sessions. Component test in `QuickQuestionModal.test.jsx`.
- **Hey Zynk learns from the wakes it missed (Matt, 2026-12-04).** A question typed or dictated in the app within ten seconds of a "Hey Zynk" the voice profile rejected means the owner said it, was not heard, and asked anyway. That clip is now labelled as the owner's voice for the next retrain. Until now a rejected wake ended in nothing, so nothing labelled it, and the profile only ever learned from the wakes it already accepted. Only a wake the profile was unsure about counts (owner score above 0.15); one it was sure about is the TV.

### Changed
- **Food log: net carbs, fiber, and corrections that stick (Matt, 2026-12-06).** On keto or low carb the log counts carbs with the fiber taken off, and "Count net carbs" in the goals turns that on or off for anyone; the bar, each entry and the reply give the net figure with the sum ("11.2 g carbs less 5.1 g fiber is 6.1 g"), and fiber for the day has its own line. Numbers you type for a food, or a food you pick by hand, are kept and used the next time you log it, until "Forget my numbers for this food". The log can be corrected by voice: "I didn't have the hash browns after all", "take the toast off my food log", "actually it was half a cup". Food someone else ate is no longer logged ("my son ate three hot dogs").
- **Food log entries stay out of the Memory Manager and Recent Memories (Matt, 2026-12-06).** There are several a day, and they have their own window. They were already kept out of recall.
- **"Was that you?" shows only when the phone is in doubt (Matt, 2026-12-06).** The morning's build asked on every rejected wake, and with a television on the Pixel showed 11 cards in six minutes for sounds its profile scored far from his voice. A profile built from forty or more recordings now asks only about a sound that came close to the voice; a newer profile still asks about any rejection, because its low scores cannot be trusted yet, but keeps quiet for ten minutes after a No or a card left alone.
- **System Controls: Snap-ins has its own line, and More holds the help (Matt, 2026-12-06).** Snap-ins sits under Kits in the main list and lists Diet with its switch, above the three that are planned; Diet is no longer on the Kits page. Getting Started is the first line until you have been through it or untick its box, and then it is under More instead of at the bottom. Help and documentation moved under More too, next to ZynkCluster and Experimental.
- **Food log: it says an entry can be tapped (Matt, 2026-12-06).** "Tap an entry to change or remove it" stands above the entries and each row has a small arrow. The first-use text and "What you can say" now ask for the amount ("a cup of hash browns") and say that without one a usual serving is counted.

### Fixed
- **"We're out of eggs" written as a Kitchen line still reaches the Grocery list (2026-12-06).** With Grocery and Kitchen both on, the on-device model sometimes wrote `[kit:kitchen add | eggs | out]`; the Kitchen kit has no list of its own, so the line made a stray row and the Grocery list never got the eggs. That line is now applied as a Grocery add, and any other line for a kit without action lines is ignored. Found by running the reply bench with several kits on at once, which it could not do before.
- **Dictation stopped by itself at 30 seconds while you were still speaking (Matt, Pixel, 2026-12-05).** The mic button ends a forgotten recording when no word has arrived for a while. With OpenAI dictation the words arrive over a live stream, and when that stream failed no word arrived, so the button read your speech as silence, stopped at 30 seconds and kept only the first half. A failed stream no longer counts as silence: the recording runs until you stop it (three minutes at most) and the whole clip is transcribed. Phone and desktop.
- **Three periods wherever you paused while dictating (Matt, 2026-12-05).** OpenAI's model now ends a sentence cut by a pause with "...". Those are dropped where the pieces are joined, and a pause has to last 1.2 seconds, not 0.7, before a sentence is cut at all. Phone and desktop.
- **Kitchen: an item listed as out that you have at home (Matt, 2026-12-05).** Each item under "Out, on the Grocery list" has a tick box; ticking it is the Grocery list's own tick, so it counts as in the kitchen from today. The Grocery list's "In the cart" heading is now "Got today", since a tick at home is not a cart, and the Kitchen's "Bought lately" is "Got lately". Saying "I already have eggs" takes eggs off the list too (one sentence added to the Grocery kit's instruction; reply bench on Sophro 35 of 41 before, 36 after, the "already have" cases 3 of 5 before and 4 of 5 after).
- **Sync through a VPN, a hotspot or any one-way link (tester Mike, 2026-12-04; KI-115).** A device that could call its peers but could not be called by them (a Windows PC behind a VPN tunnel and its firewall) sent its changes but never received theirs: a pull was served by the peer connecting back, and that connection failed. The batch now comes back in the pull reply and the caller acknowledges it on its next request. A device on an older build is still served the old way. Harness tests b35 and b36.

## [0.9.7-beta2] — 2026-12-04 <!-- branch v1; pre-release for testers, built from the version commit -->

### Fixes and polish (2026-11-29 to 12-04)

- **The Kitchen button opens your kitchen (Matt, 2026-12-04).** It used to send "What can I make tonight?" at once, while the Grocery button opens a list. It now opens a window with what the kit counts as in the kitchen: the three tick lists, where you untick what is gone, tick a usual item or add your own (the onboarding lists are one household's usual items; another kitchen holds other things), what was bought lately on the Grocery list and what is out, and the question as a button at the bottom. Own items also stay when the lists are edited on the Kits page.
- **"Forget everything from this kit" clears the kit's answers on every device (desktop, 2026-12-04).** The write was local, so the device that forgot lost its tick lists while the others, and its own sync row, kept them.
- **Desktop on an Nvidia card: the page froze while the window still moved (Matt's desktop, 2026-12-04, twice on the Kits page).** WebKitGTK's DMA-BUF renderer hung inside the Nvidia driver after a large relayout; the page process's crash dump had its main thread in the driver's EGL library. The app now turns that renderer off at startup when the Nvidia kernel module is loaded (Tauri's documented workaround for this), unless the variable is already set by hand.
- **Hands-free web search (Matt's report, 2026-11-30):** the line the model wrote before deciding to search ("let me flag it for a search") no longer lands in the thread as a second reply after the searched answer, with its memory marker showing. A first turn that only announces the search is dropped; one with an answer in it keeps its place before the searched answer.
- **Less clutter around the message box (Matt, 2026-11-29):** one button per kit above the box (the Grocery button opens the list; a kit with several ready-made messages shows them on a tap); the buttons under a message show on the latest exchange only, an older message shows them on a tap; the scroll-to-bottom arrow is small, half transparent and bottom right.
- **Kits: a tick while the questions are open turns the kit on (Matt's Pixel, 2026-11-30).** Ticking the box a second time used to reopen the questions with the saved answers, which wiped what had just been typed and looked frozen. Now the tick is the "Turn on" button, with the answers typed so far.
- **No dot on the app icon (Matt's Pixel, 2026-11-30).** The after-update and after-restart notices, and the memory-question cards, now use notification channels that never show a badge; the old channels are deleted on first use, which also clears the dot they left.
- **Report a problem includes the Hey Zynk log by default (Matt, 2026-12-03).** A tester's report about missed wakes arrived without it. The box can still be unticked; what you said stays out unless the conversation box is ticked too.
- **Setup ends with "Add an API key" (Matt, 2026-12-03).** When the first-run setup finishes without a local model, its last screen says so and the first button opens the Current Model page, where the keys are. Before this the wizard ended with "Launch" and the only way to the keys was the warning banner.
- **Kitchen kit, second form (Matt, 2026-12-03): it knows what is in the kitchen.** When it goes on it asks three tick lists, cupboard, fridge and freezer, spices, next to the four questions. From then on what you buy on the Grocery list counts as in the kitchen for two weeks and "we're out of eggs" takes eggs out again. "What can I make tonight?" suggests from what you have, within your way of eating, and says what is missing (on the list, when the Grocery kit is on). Give it a recipe and ask for it keto or for two. The "How did it go" button is gone. Measured with the reply bench on the 4B on-device model (`labs/reply_bench/cases_kitchen.json`): four of four cases, three runs each, after two wording rounds (the model first said it could not see the kitchen, then missed an item marked out).
- **Kitchen is the first paid kit; Grocery is the free one (Matt, 2026-12-03).** A one-time purchase on containai.ai; the code from the thanks page goes in on the Kits page, is checked with ContainAI once, and unlocks the kit on all your devices. Until the store is live the kit is free in the betas and the page says so.
- **Timer and alarm: a Stop page over the lock screen (Matt's Pixel, 2026-12-03).** When a timer goes off on a locked phone, a page with the line and one Stop button comes up without unlocking, the way the Clock app's alarm does. Only that page shows, not the app. Before this the Stop button was in the notification, which the lock screen did not show, so the phone had to be unlocked and the app opened.
- **Kits: "How it works" instead of "What it tells Zynkbot" (Matt, 2026-12-03).** The link under each kit showed the raw instructions, which read like a system prompt; it now shows a plain description of what the kit does and where its data lives. The Stop page's permission, which Android 14+ lets Google Play or the user switch off, is offered once after the first timer set in the app when it is off.
- **System Controls: a "More" line (Matt, 2026-12-03).** Snap-ins, ZynkCluster (desktop) and Experimental sit under one "More" line at the bottom, closed until tapped. Nothing removed.
- **The Hey Zynk voice profile is taught with noise (2026-12-03, KI-069).** A tester's profile, taught in a quiet room, rejected his voice over highway noise until he taught it again in the car. The phone now also teaches from copies of each clip with a synthesised fan and road bed mixed in, so nobody has to go out to the car; a profile taught before this is taught again once. Measured on the desktop: more wakes kept in steady noise, nothing changed on clean clips, a few more false triggers let through in noise. Television and kitchen clatter stop the wake-word model itself and need a model trained with noise, which comes after 1.0.

### Power (2026-11-27, from the performance and power gate's first measurements)

- **The on-device model is unloaded when idle.** After ten minutes without a local-model call on the phone (thirty on the desktop) the model leaves memory; the next question loads it again, a few seconds, and reads its prompt in full. Before, a 4B model held two to three gigabytes for as long as the app lived, which on a phone costs other apps and makes Android likelier to kill Zynkbot in the background, where the wake-word listener runs.
- **An unreachable sync partner is left alone for longer and longer.** With the laptop off, the OnePlus pinged it every 15 s and built it a 300-row first-contact slice every few minutes all night (409 failed attempts in eleven hours). Each failure now doubles the wait before the next try: the heartbeat from 15 s up to two minutes, the sync from a minute up to ten. The first sign of life from the partner, its own heartbeat reaching us or an answered ping, ends the wait.

### Kits: Grocery and Kitchen (2026-11-27, Matt's mother's request of 2026-11-26)

- **A Kits page in System Controls**, between Knowledge Base and Snap-ins. A kit is a packaged use of the memory: standing instructions while it is on, a namespace of its own, a couple of opening questions, and two or three ready-made buttons above the message box. What it tells Zynkbot is shown in full; "Forget everything from this kit" deletes its memories on every device. Garden, Workouts, Reading and Household are listed greyed, labels only.
- **The Grocery kit.** "We're out of milk", typed or said to Hey Zynk, puts milk on the list with its section and any quantity; "got the eggs" ticks it off. The **My list** button above the message box opens the list window: items still needed grouped by section in store order with a tick box each, "In the cart" for what is ticked, a line to add by hand, and "Usual items" with when each was last bought and a + to put it back. Items are memories, so they sync and back up like any other.
- **The Kitchen kit**, as designed in 2026-09: what you cook, how it went, what you like and refuse; what to make tonight; how the week went.
- **A kit is the same on every device (2026-11-28).** A kit switched on, or answered, on one device is on with the same answers on the user's other devices, over ZynkSync; its list items already travelled as memories. The Kits page says what turning a kit off keeps and that buying a kit is how the project is supported. Ensemble's tip, its window and Getting Started now give the news example: it searches the web, pulls the sources together and says where the models disagree (Matt).
- **The Kitchen kit is about cooking only (2026-11-28, Matt).** Its two meal-log buttons ("Log what I just ate", "How am I doing this week?") are gone; a meal log with macros is the Diet snap-in, a paid one. The kit keeps "What can I make tonight?" and a "How did it go" button that starts a Remember line.
- **A kit says what you can say to it (Matt, 2026-11-29).** The first time a kit goes on, a card under it lists the things to say ("we're out of coffee", "got the eggs", "take bread off the list"); afterwards it sits behind "What you can say". The lines are the kit file's `intro`. The tick on the Kits page now moves the moment it is tapped instead of after the write. The page's line reads "Give your memory a job".
- **A removal from the grocery list is said back and can be put back (KI-114, Matt, 2026-11-28).** The bench showed "I had milk with breakfast" taking milk off the list. Now a removal keeps the item for a week under "Taken off the list" in the list window, with a Put back button, and every reply that took something off ends with the app's own words: "Taken off the list: milk. If that's wrong, say "put milk back"." Said aloud hands-free as well. The ✕ in the list window works the same way; "Forget everything from this kit" still deletes outright.
- **Several kits on at once (2026-11-28, Matt).** With more than one kit on, the row above the message box shows one small button per kit; tapping a kit shows its ready-made messages in place, with a way back. With one kit on, its messages show directly, as before.
- **"Forget everything from this kit" works on a kit that is off (2026-11-28).** The link sat with the kit's other links, which only show while it is on, although the Kits page says to turn a kit off and then forget.
- **The reply bench scores kit lines (2026-11-28).** `labs/reply_bench/cases_grocery.json` runs 35 everyday grocery sentences through the on-device model with the Grocery kit on: 31 of 35 right in three runs each, the misses being "we're out of coffee" (sometimes no line), "I bought the coffee" (removed instead of bought), "a dozen eggs" (quantity dropped) and "I had milk with breakfast" (milk removed). Two rewordings measured no better, so the kit's text is unchanged. The Kitchen kit was walked end to end on an isolated desktop instance: the dish stored, the suggestion kept to keto and avoided the refused food.
- **The TV teaches the voice profile what is not the owner (KI-112).** A wake the profile rejects outright is labelled a false trigger on the spot, and the profile retrains once ten new false clips have arrived, not only after five new real ones. On 27 November the OnePlus took 122 TV triggers in a morning, none of them training material, and answered the few that scored between 0.5 and 0.7.
- **Timer ring on the lock screen.** The ring notification is now public, so its Stop button shows on the lock screen and works without unlocking; before, the phone had to be unlocked and the app opened (Matt). Its text no longer claims "Hey Zynk" can stop it.

### Repository

- An unused cloud-only fact-extraction module (`llm_fact_extractor.rs`, superseded on 24 October) is removed, after an audit on 27 November confirmed every memory judgment (extraction, links, the conflict card, the web-search decision, kit list lines) runs on the local model when one is selected; Child Mode remains cloud-only by design.
- The Tests workflow had failed on every push since 18 November over one unused variable; removed. The Release workflow no longer starts on a version tag (betas are built locally since 9 November); it runs only by hand.

## [0.9.7-beta1] — 2026-11-27 <!-- branch v1; pre-release for testers, built from 43c2f74 -->

- **Ten findings from a code review of everything since 0.9.6, nine fixed** (2026-11-26). The weekly backup reminder re-arms after a backup (the backup date was written to a database connection already closed, so it never was). Settings that still name an older Anthropic model such as Claude 3.5 or 3.7 Sonnet work again (the new "effort" field was being sent to models that reject it). The History list no longer drops real threads once there are more than a page of them. Editing mode no longer spends two to three seconds on the phone computing memory embeddings it then threw away. The Quick question window no longer pops the keyboard back up on the phone whenever something else in the app changes. A thread continued in the same second it was closed, from any device, counts as open again. A failed address probe to a peer is remembered for thirty seconds instead of ten minutes, so a phone that rejoins Wi-Fi with a new address is not ignored for that long. A local model that writes its answer before a thought block now streams the answer instead of showing an empty bubble until the end. The "is this a local model" test is one function instead of four copies with two meanings. The tenth finding, a voice profile from before 2026-11-26 restored onto a fresh install, keeps its rule (teach the phone once, two minutes) and gets an honest sentence on the Voice page. Also on the Voice page and in the guide: the teaching card asks you to vary how you say the wake, quick and slow, louder and softer, since the profile keeps more of your real wakes when the twenty are not all alike (Matt's own finding, 2026-11-26).
- **One scrollbar for the whole app, and one ZynkCluster window** (Matt, 2026-11-26, Linux desktop). The engine's default scrollbar, wide and light with square ends, stood out against the dark theme in the conversation, the sidebar and every window, and ran over the rounded corners of a window's frame. Every scrolling area now has the same thin, dark, rounded bar, and a window's body scrolls inside its frame instead of the frame scrolling. The Memory Manager's filter row wraps, so Refresh is never pushed off the card. The ZynkCluster row in System Controls opens the ZynkCluster window itself; the page with one button that opened it is gone.
- **The ZynkCluster window says what has been measured** (Matt, 2026-11-26). It still described a graphics-card cluster in its design phase, with Python prototyping ahead and 13 GB of graphics memory per node. The window now tells the current story from `labs/moe_poc`: a model too big for one computer run across ordinary PCs with a lot of memory, the first step measured on two home machines in November 2026 (a 120-billion-parameter open model answered across a 62 GB desktop and a 16 GB laptop), what comes next, what it needs, and what is not claimed. Getting Started and Why Zynkbot say the same in a line each, and the sidebar row no longer says "Upcoming".
- **Each phone keeps its own voice profile** (Matt, OnePlus, 2026-11-26; KI-069). The "Hey Zynk" voice profile taught on one phone used to travel to the others with the API keys. Microphones differ: on the OnePlus the Pixel-taught profile heard the owner eight times and rejected six as "not the owner". Now a profile records which phone model taught it and enforces only there; on any other phone the Voice page says the profile came from another phone and offers Start, and "Hey Zynk" is ignored until that phone has been taught its twenty. The profile still goes into the cloud backup, so a reinstall of the same phone needs no teaching. A phone that already has a profile never takes one from a peer.
- **Once-a-day version check** (Matt, 2026-11-26). The app reads a small file on containai.ai that names the newest release and shows one line in the sidebar, under Help and documentation, when a newer version exists. The request carries the version and the platform and nothing else; no identifier, no account, nothing from your data. The site's ordinary server log then shows how many copies of each version are in use, which is the only thing learned, and the first honest count of installs. A switch under the same line turns it off; it is off in HIPAA mode. The privacy page on containai.ai and FEATURES.md say the same.
- **"Hey Zynk" comes back by itself after the app's process dies** (OnePlus log, seven mornings 2026-11-19 to 11-25; KI-109, second part). When Android restarted the listener after a crash, an update or a swipe from Recents, the restarted service had no instructions and sat there empty, while the page and the boot start both counted it as running; the phone heard nothing until the app was opened. The restarted service now resumes from the saved Hey Zynk switch; a service object that exists but was never started is no longer counted as running, so the assistant service and the boot and update receivers start it properly; and if Android will not allow it at that moment, a notification offers a tap that does.
- **"Hey Zynk" works at the home screen of a phone with a live wallpaper** (Matt, OnePlus, 2026-11-22; KI-111). The wallpaper's silent video player counted as "this phone is playing audio", so every wake word said at the home or lock screen was dropped, and each was filed as a "not the owner" clip for the voice profile's training (248 of Matt's own since the phone's reset). Playback no longer ends a detection: it is noted in the log and the voice profile decides, as it does for everything else. Only while the voice is being taught does playback still stop a clip, and no dropped clip is labelled any more.
- **No more crash at Android's six-hour limit on the sync notification** (OnePlus, 2026-11-22 03:41; KI-110). Android 14 allows the "Memory sync active" notification's service six hours a day and then asks it to stop; it did not answer, so the system killed the whole app every night, and the wake-word listener came back deaf until the app was opened (KI-109's open part). The service now stops cleanly when asked; the sync server in the Rust core and the listener go on, and the notification returns the next time the app is opened.
- **Quick question searches the web by itself** (Matt, 2026-11-18). When the model asks for a web search, the window has no "search?" button to offer, so it runs the search at once, as hands-free does: the streamed request no longer lands in the box as the answer. A cloud model's own search comes back written; a local model gets results and a second turn writes the answer. The answer shows its sources, and the thread keeps it as "Web search: <query>" plus the answer, under Earlier.
- **Conversation History: the groups are drop-downs** (Matt, 2026-11-18). Each group (Current thread, Pinned, Today, Yesterday, This Week, then the months) has a bar with its name, an arrow and the number of threads in it; a tap opens or closes it. The recent groups open by default and the months closed, so a long history is a short list of months until one is opened. A search still shows one flat list.
- **Ensemble keeps every run** (Matt, 2026-11-18 on the OnePlus; a long answer was lost when the window was closed by accident, and nothing had saved it). Every run is now filed by the backend into one standing Ensemble thread before the result reaches the window: the question, the synthesized answer, and the models' own replies, the coordinator and any web sources on the row. **Earlier** in the Ensemble window lists the runs, newest first, with the replies under a fold, on every synced device; the thread is kept out of History and the thread-to-resume choice, as the Quick questions thread is (`is_hidden_thread` in `commands/conversation.rs`). **Add to conversation** now really saves the exchange into the open thread (`add_ensemble_to_thread`); it used to put it on screen only, gone on the next restart and never on the other devices. HIPAA mode saves neither, as for a searched answer.
- **Memory Manager: ✕ steps back before it closes, and reopening starts fresh** (Matt, 2026-11-18). On a memory opened from About me, ✕ returns to About me instead of closing the Memory Manager; on the phone's memory detail it does what Back does; only the list's ✕ closes. A Memory Manager closed by accident deep inside About me used to come back on that screen; it now forgets its place when it closes.
- **Every window uses the same frame** (ui-redo, 2026-11-18). The windows that open from chat drew their own box each, with its own title bar, close button and width, and on phones a floating ✕ in a corner. They now use the page shell the System Controls pages have had since 0.9.6-beta5: a card with the icon and title at the top and one round ✕, full screen on a phone, centred on the desktop. The shell gained a layer setting, close-button wording, a way to turn off tap-outside-to-close (the conflict card, the backup-key card, the Einstein loading screen) and two sizes: small for a prompt with a line or two (the ZynkSync device name, the backup key, teaching your voice) and wide for the memory graph, the Memory Manager on the desktop, Ensemble, Why Zynkbot and the conflict card. Converted: Memory Manager, About me, the memory graph, Voice, Voice Commands, Ensemble, ZChat, the ZynkLink file browser, Quick question, the conflict card, Snap-ins, User identity, Getting Started, Cost guide, About, Why Zynkbot, Report a problem, ZynkCluster and the Einstein loading screen. Behaviour inside each window is unchanged.
- **Conversation History: a thread from today was hiding at the bottom of the list** (Matt, 2026-11-18 on the OnePlus; an ice-maker thread closed with New looked deleted). The groups were drawn in the order they were first met, and since the 11-01 change listed a pinned thread under its date as well, the pinned threads created Yesterday and the month groups before any unpinned thread from today was reached, so Today was drawn last, below October. The groups now come in a fixed order (Current thread, Pinned, Today, Yesterday, This Week, then the months newest first) and every thread is listed once: a pinned thread only under Pinned, and the thread in use only under Current thread, back under Pinned when the user leaves it (`groupSessions` in `ConversationHistoryPanel.jsx`).
- **A phone call no longer leaves "Hey Zynk" deaf** (Matt, 2026-11-17 on the Pixel; KI-109). Android hands the microphone to a call, and the stream the listener already held came back silent for seventeen minutes after a one-minute call. The listener now watches the phone's audio mode and treats a call (cellular, or a voice or video call in another app) like another app's recording: the stream is closed when the call starts and a fresh one opened a moment after it ends. Phones below Android 12 have no mode listener and are caught by the once-a-minute watchdog instead. The user guide now also says that holding the power button opens Zynkbot's voice prompt when the phone's gesture is set to the digital assistant. Still open from the same evening: closing the app from Recents kills the listener with the process and a restarted service waits for the page (KI-109, second part).
- **New closes the thread on every device, and an unclosed thread opens by itself** (tester Mike, 2026-11-17). The 11-12 Continue line answered Mike's first message, not what he meant: a thread he is still using should be on screen on whichever device he opens next, and one he has finished with New should not come back, least of all on three devices. The app now opens to the thread last written to, on any device. New marks it closed (`closed_at` on the session row, migration 0029, synced like a pin with the newest press winning); a closed thread is not opened or offered again, and no older thread is shown in its place. A message sent in a closed thread reopens it. The Continue line and its state are gone (`close_thread` in `commands/conversation.rs`; `get_latest_thread` returns nothing for a closed thread).
- **Cloud replies took a minute on the phone; the models were thinking in silence** (Matt, 2026-11-16 on the Pixel). Three Editing-mode requests took 52 to 87 seconds; one Claude reply produced 4096 tokens and no text. Sonnet 5, Opus 5, gpt-5.x and Grok 4.5 all reason before they answer when the request does not say how much, the app said nothing, and the reasoning shared the reply's 4096-token allowance with the answer. Every chat call now asks for low effort (`output_config.effort` for Claude on the models that take it, `reasoning_effort` for gpt-5.x, the o-series and Grok 4.5 and later; `ZYNK_CLOUD_EFFORT` in `.env` overrides the level), the allowance is 8192 tokens, and a reply that spent the whole allowance thinking is reported as that instead of "empty reply". Measured against the live APIs with the old and new request shapes (three runs each, same paragraph as a screenshot): Grok 4.5 fell from 23 to 33 s before the first word to 5 to 8 s; Sonnet 5 and gpt-5.4 answered in 1 to 2 s both ways, so their minute-long Pixel replies were not reproduced with a stand-in prompt and the Pixel check is what confirms the fix for them (`docs/KNOWN_ISSUES.md`, KI-108).
- **Editing mode sends a short prompt and the task modes store no memories** (Matt, 2026-11-17). Editing used to get the whole companion prompt, 30 recalled memories, 8 turns, the MEMORY-line and web-search instructions and the pictures from earlier turns, and then "return the text and nothing else"; the reasoning models deliberated over the contradiction. It now sends the editing instruction, the text returned last (so "shorter" works) and the new text (`chat_modes::editing_prompt`), recalls nothing and asks for no MEMORY line. Tool, Premise and Editing conversations no longer teach Zynkbot anything about the user (`chat_modes::records_memory`): a tester's Editing-mode paste about a family member's surgery had produced two memories on Claude and GPT. "Remember:" still stores in every mode. The outcome column for such a turn reads `mode_skipped`. The Mode menu says "Remembers nothing about you" on those three.
- **A forgotten mic stops by itself** (Matt, 2026-11-15). The mic button had no limit: a recording left running while the user walked away ran until Stop was tapped minutes later, and then took a long time to stop, with minutes of nothing to transcribe or a clip too large to upload. On every platform the button's recording now ends 20 seconds after the last new word, 30 seconds in if nothing was said, and after 3 minutes regardless, and the words so far go into the box exactly as if Stop had been tapped. Hands-free keeps its own shorter timers. Desktop: `vosk_desktop::BUTTON_*` and a "dictation-ended" event; Android: `Dictation.BUTTON_*`; the Windows browser-audio path watches loudness instead of words.
- **A long message is searched by its parts as well as whole** (Matt, 2026-11-12). A 114-word question about a hair routine recalled one memory, an irrelevant one, on the phone: the whole message embedded as one text scored every hair memory under the line. A message of 40 words or more is now also cut into parts of about 20 words at sentence ends, each part is embedded, and a memory's meaning score is the mean of its score against the whole and its best against a part. The real message goes from not returned to first; the 51 older bench questions keep their ranks (BENCHMARKS, section 2). A phone pays one to two seconds on such a message.
- **The fact extractor is told what a fact is** (same evening; measured 2026-11-15). Rules added to the call that lists facts: a thing the message calls only "that serum thing", with no name for it in the exchange just before, gives no fact, even when the rest of the message does; a pronoun or "the new shampoo" takes its name from that exchange; a thing the user only mentions that is not theirs (a neighbour's new gadget) is not a fact about the user; three facts is a ceiling, not a target. Four cases from that evening joined the memory bench, the hair message among them, and the bench ran three times per model before and after. The cloud model (GPT) stored junk on 4 of 28 no-fact messages before and on 0 to 1 after, invented 4 before and 2 to 3 after, and found 70 of 72 facts both times; the phone model found 69 before and 70 after, with junk on 2 messages before and 1 after. The one it still keeps is "has a serum thing": the fine-tune taught it to keep such lines and the prompt cannot unteach it, so that waits for the next training run. Three wordings were tried; the first cost the cloud model a vet-visit message's facts and was dropped (`docs/BENCHMARKS.md`, section 1).
- **Contractions are not names.** The fallback entity extractor passed "i'm" as a name of the question, which weighted the search towards memories holding it; common contractions are on the stop list now.
- **A backup reminder** (Matt, 2026-11-12). Once a week, when backup storage is set up and memories have changed since the last backup, one line appears over the conversation: "Your memories were last backed up 9 days ago", with Back up now and Later. The backup's date is read from the bucket, so a backup made on any device counts; Later quiets it for a week; a device without backup storage sees nothing. No setting (`get_backup_reminder` and `snooze_backup_reminder` in `commands/backup.rs`).
- **A name correction is no longer thrown away as a duplicate** (found in the 10 November review). "Maria is Marta" puts every memory holding the wrong name in front of the relationship check with a score of 1.0, and the duplicate check read that set score as "already stored" and dropped the correction. The forced candidates are now ignored by that check; the pure-similarity check after it still applies, with a test.
- **HIPAA mode keeps the typed message out of the app log.** The chat and Ensemble request lines in `logs/zynkbot.log` showed the message in every mode, up to 1,500 characters. In HIPAA mode they now show the length only, as the audit file does.
- **Two sync commands no screen called are gone** (`unpair_device`, `remove_zynksync_device`); the service method they used ignored its argument and is now `leave_sync_network`, which is what it did. Expelling one device and leaving the network work as before.
- **Quick opens fresh each time** (Matt, 2026-11-12, Pixel): closing the window clears the question and answer; the exchange stays under Earlier. The **phone's button grid** puts the two most used on top, Memories and Send, with Ensemble and Quick under them. The **Memory Manager page on a phone scrolls** when the Storage panel is open, the panel leaves room under Clear All for the floating ✕, and the floating ⚙️ is hidden while the page is open, as for every other window; the two sat over the panel's last row.
- **Quick question** (Matt, 2026-11-12). A "⚡ Quick" button, in the top-right cell of the phone's button grid and under Send on the desktop, opens a window for a one-off question answered without the open conversation's history, so a thread in progress is not interrupted and nothing typed in its box is lost. The question can be dictated, the answer copied, and "Earlier" in the same window lists the questions asked before. The exchanges live in one standing thread that is kept out of History and the Continue line (`is_quick_thread` in `commands/conversation.rs`), so History is not filled with one-liners.
- **The app opens to an empty conversation and offers the last thread on one line** (tester Mike, 2026-11-12). Mike did not want the thread he was using on one device to appear when he opened another. A fresh start now shows an empty conversation with "▶ Continue: <title>" at the top, naming the thread any device wrote to last; one tap carries on there, and the line goes away once a message is sent in the new conversation. No device switches to another device's thread by itself any more; a thread on screen is still refreshed when it is continued elsewhere. The restore of the backend's current session on start is gone with it (`get_latest_thread` now returns the title too).
- **Backup storage: the Cloudflare setup is spelled out** (Matt's father, 2026-11-12). The Backup storage card now lists the three steps (account, bucket, API token), says that Cloudflare takes only lower-case letters, numbers and hyphens in a bucket name, lower-cases the name as it is typed, checks it against Cloudflare's rule before saving, and has a Copy button so the name can be pasted into Cloudflare unchanged.
- **Stop is in the conversation, not in the button grid** (Matt, 2026-11-10, on trial; this is one commit so it can be taken back alone). A red "■ Stop" shows on the waiting line before the first word, on a reply while it arrives, and on the reply being read aloud, including one the app reads out by itself. The grid's Stop button is gone and Send fills its place: across both columns on the desktop, over both rows on a phone. That place is kept for Quick question.
- **A local model whose file path contains a provider's name is answered on the device** (found 2026-11-10). The backend string for a local model is its file path, and the code matched that string against provider words ("claude", "gpt", "openai", "grok", "xai", "anthropic", "mistral") before it looked for `.gguf`. A model file named `Mistral-7B-Instruct.gguf`, or any model in a folder with "claude" in its path, was answered by that provider when its key was set, while the page said the local model was in use and the reply came back in the local model's name. Every such check now tests for a local model first: the reply call, the key fallback, the memory calls, hands-free on the phone, the fact extractor, Ensemble's coordinator and members, and the web search engine choice.
- **Stop on the phone, second pass** (Matt, 2026-11-10): Send is back to its size (a Send over both rows was huge), the top-right cell of the grid stays empty until Quick question takes it, and the scroll-to-bottom arrow sits on the left, where it no longer covers the red Stop of a reply arriving.
- **HIPAA mode stops a message that holds an identifier, and removes identifiers from recalled text** (Matt, 2026-11-10). Until now it checked only the typed message against seven patterns and refused the whole message on a match. The HIPAA guide's own example, "My patient John Smith, DOB 01/15/1985, MRN 4829201", matched none of them and went through whole; "(555) 123-4567" was missed; "I walked 10000 steps" was refused as a ZIP code. Now ten kinds are looked for: record or member number, card number, SSN, phone, email, labelled birth date, street address, ZIP, IP address, and a name introduced as a patient's. A typed message or attached file with one is not sent: the reply says what was found, and nothing is logged, stored or sent, because a matching identifier is a sign of other patient detail the patterns cannot see. Memories, Knowledge Base passages and web pages recalled for a question have their identifiers replaced by a tag such as `[phone number removed]` just before the model call, for every backend, and the reply says what was removed: refusing over text the user cannot see would be baffling. Ensemble does the same with the question and the shared context. The audit log records both as counts (`phi_detection_blocked`, `phi_removed`), never the text. The HIPAA guide, the containment document, FEATURES, README, DISCLAIMER, the About card and the HIPAA case study describe this behaviour; the case study no longer gives detection accuracy figures, which nothing in the code measures, and no longer describes an 8-hour memory expiry, which does not exist. The diagnosis, dosing and treatment refusals now run first; before, "my name is" in the message or a classifier that failed to load skipped them. The audit folder is in the app data folder, not wherever the app was started from. Still not caught: a name with nothing to mark it, an address in lower case, a date not marked as a birth date, anything in a picture, and a query sent by the Web button. Hands-free answers on the phone still run as Sovereign.
- **The containment mode is remembered.** It was held only in the page, so every start put the app back in Sovereign; someone who chose Guardian or HIPAA had to choose it again each time. The choice is now saved in the device's settings and read back at start. It is per device: it is not synced and is not in the backup.
- **Ensemble follows the containment mode.** It ran no check in any mode; only its button was disabled, and only in Child mode. The question now gets the same check as a typed message: a Guardian or HIPAA refusal appears in the Ensemble window and no model is called, a Sovereign warning is put in front of the combined answer, and HIPAA mode removes identifiers from the question and from the memories and Knowledge Base text the models share.
- **Getting Started and About say what is true today.** The "API key" box now says that your data is still protected with a cloud model (memories and conversations stay on the device; providers keep API requests for a limited time, for security reasons), and the "Local model" box no longer claims privacy as its own. The "Try it in the kitchen" step is gone until the kitchen kit exists; the Einstein demo is the first thing to try. About no longer calls local models an unoptimized prototype: it says they run on the desktop's processor by default, on an NVIDIA card when built with CUDA, and on Android phones. The memory-versus-RAG paragraph now mentions the Knowledge Base.
- **A local model no longer answers a statement with "I've noted that".** One sentence of the on-device prompt changed: "do not say whether you have it stored" became "and say nothing about noting, saving or storing it". Measured on the reply bench before and after, on the 25 existing messages and 29 new ones (`labs/reply_bench/cases_2.json`): Gemma 4 12B wrote "I've noted" in 18 of 57 statement replies before and in none after, Gemma 4 E4B in 5 and none; Sophro did not say it before or after and its score is unchanged within one case (`docs/BENCHMARKS.md` section 5).
- **Getting Started and About point at controls that exist.** The guide sent people to "Settings", a demo section, a user ID in the top right and a "Clear All Memories" button, none of which are there; it now names System Controls, the Getting Started page, Info, and Storage then Clear All. Web search no longer claims SearXNG, the Knowledge Base lists PDF and Word and mentions the KB switch, Ensemble lists Grok and Mistral, and Snap-ins are described as planned rather than as a working therapist system. The claim of "schema-based routing" is removed from About.
- **The ten architecture documents were checked against the code** (`docs/architecture_and_development/`, each dated 2026-11-10): the model, memory pipeline, prompt, relationship, graph, database, containment, HIPAA and Android documents now describe what the code does, including the limits found on the way (a containment mode is not saved between starts; HIPAA mode checks the typed message only).
- **The two links at the foot of About open the browser.** "View on GitHub" and "Documentation" were plain web links, which the app window ignores, so a click did nothing on the desktop or the phone. They now hand the address to the system browser, as the other links in the app do.
- **Enriching an older memory survives a chatty model.** The step that adds a date, tags and named things to a memory stored before those fields existed required the whole reply to be JSON and skipped the memory ("extras parse failed: trailing characters") when the model wrote a sentence around it. It now takes the first complete JSON object out of the reply, as the relationship calls already did.
- **The desktop's download list is new, and says what each model is good for.** The setup wizard and the install scripts offered Qwen3 8B, a DeepSeek R1 distill and an "uncensored" Llama from 2025 with a few words each. They now offer Gemma 4 12B ("the clear pick if you have the RAM"), Gemma 4 E4B, Qwen3.5 9B and Ministral 3 8B, one line each from the benches on what it does well and where it fails (Matt, 2026-11-09: a variety of origins, with the differences shown rather than hidden). Every file is checked against its checksum after download; the install scripts now offer Sophro itself as the Zynkbot model, not the base Qwen3-4B file they still named.
- **Gemma 4 files get Gemma 4's prompt format.** The engine spoke to them in Gemma 3's markers; the 12B file then opened its thinking channel at the start of every reply and the tokens showed. The builder now uses the `<|turn>` markers, a system turn, and closes the thought channel the way the file's own template does with thinking off. The E4B file thinks anyway and closes the channel itself, so the engine cuts the thought out of the finished reply and holds the token stream until the channel closes; a Gemma 4 reply shows a little after it is generated.
- **A Ministral 3 file gets the Mistral prompt format.** Its file name says "ministral", not "mistral", so a model placed in the folder was spoken to in the generic format; the engine now maps the name and the `mistral3` architecture to the Mistral Instruct format.
- **The reply bench reads local models next to the cloud models.** `labs/reply_bench` takes several backends in one run, GGUF files with the on-device prompt and the cloud providers with theirs, and was used to compare four candidates for the desktop download list (`docs/BENCHMARKS.md` section 5): Gemma 4 12B passed 24 of 25 cases and 45 of 49 relationship cases, the best of any local model.
- **A memory's event date no longer shows a day early.** The day something happened is stored as midnight UTC; the Memory Manager read it as a moment in time and printed it in local time, so west of Greenwich every event date came out as the evening before. It is now read as a day.
- **Relationship links are in the cloud backup.** The backup carried memories, conversations and keys but not the links between memories, so a restore came back with the facts and none of their relationships; after the fresh installs of 2 November every device descended from one backup file, which is how every link made before then was lost. Each link is saved with its two memories named by the hash of their text (memory ids differ between devices), put back on restore between the memories that are there, and sent on to the other devices. Older backups without links restore as before.
- **On Android, the "Zynkbot was updated" notice takes itself down** once the assistant service is bound again; it used to stay until tapped even when the Z was already back.
- **The on-device model's instructions rewritten as one short block (KI-106).** Sophro answered a plain statement as something to look up: "I don't have that address in my stored memories", "I've updated that in my records", "I remember now". The prompt had grown by patches since 2026-10-24: an opening rule to answer "the question" against the memories, a later line saying never to say there is no record, and a last line that labelled every message a question. It is now about 185 words: the companion voice, one paragraph on the memories, one paragraph for a statement (reply to it briefly, as a friend would; take it as true even where a memory says otherwise; it is saved on its own, so do not check it against the memories, do not ask whether to remember it, do not say whether it is stored), the web-search rule, the name, keep it short; the last line reads "USER'S MESSAGE", and the memory list is headed "What the user has told you before" rather than "stored memories", a word the model was handing back. Measured before shipping with the new reply bench (`labs/reply_bench`): 25 messages with the memories recall would find, run through Sophro on the desktop with the phone's own prompt, two runs each; the shipped prompt passed 20 of 25 (6 of the nine statements), the new one 22 of 25 (7 of nine, five runs per case); about one statement in five still draws "I don't have that info" from the model. Still wrong under either prompt: a question about a personal detail the memories do not hold ("When is Dana's birthday?") is offered as a web search.
- **Choosing the on-device model says, once per session, that its memories take longer.** The line above the message box reads "On-device model: new memories and their links take a minute or two longer to appear than with a cloud model" the first time a `.gguf` model is picked, so the wait is not taken for a failure.
- **On the phone, a new memory is written as soon as the fact is extracted; its relationships are added afterwards.** The on-device model's three calls per message (the reply, the fact, the links) ran one after another and the memory was stored only after the last, two minutes and more on the Pixel, so a question asked a minute after a statement found nothing (2026-11-09). The fact now goes to disk after the second call and the links call runs against the stored row; a contradiction card is raised about the stored pair as before.
- **Send ends a running dictation (KI-107).** Pressing Send while dictating ends the recording and sends its final transcript, so words spoken before Send that had not reached the screen yet go too; before, the recording went on and kept putting the sent text back into the box. The thread header's whole-conversation copy button is gone: each message has its own Copy button, which copies that message alone.
- **A peer's address is taken from its request only once the device there answers as that peer (KI-105, GitHub #34).** A request that arrives through a VPN tunnel carries the tunnel address, which works in one direction only, and one forwarded by another computer carries that computer's address; until now either replaced the peer's working address and sync to it failed until the right address showed up again. The receiving device now asks the new address who is there first (three seconds at most, once per ten minutes for an address that failed) and keeps the known address otherwise; the log says why. A sync answer that says "a different device answers here" is now logged in those words.
- **Hands-free listens through the phone's voice-recognition audio path (KI-069, GitHub #35).** The microphone is opened as `VOICE_RECOGNITION` instead of the raw `MIC` source, which lets the phone apply its own filtering for road noise and echo where it has any. Wake word, voice check and dictation all use the one stream.
- **The on-device model is told that memory is automatic (KI-106).** Sophro answered "Is that something you want me to remember?" to a plain statement and prefixed later replies with "I remember now"; its prompt now says what the user tells it is saved on its own, never to ask, and to state a recalled fact plainly.
- The tips shown on an empty conversation now cover the Mode menu: one on the menu itself and one each for Tool, Debate, Premise and Editing, in the style of the "Remember:" tip.
- **"Hey Zynk" has one path on Android.** The wake-word service kept a second, older copy of a hands-free turn (its own Vosk dictation, native answer and a transcript notification that opened the app) for the case where the phone had not bound Zynkbot's assistant service. It answered differently from the assistant session and had drifted from it (KI-051). It is removed: when the assistant service is not bound, the turn ends with the closing tone, a loud log line and one "Hands-free needs setup" notification that opens the Default-apps picker. About 240 lines of Kotlin and JavaScript removed and 50 added for the notice. The Android baseline checks in `labs/android_baseline/` were taken on the Pixel before and after.
- **The memory map replaces the relationship graph.** The Memory Manager's picture used to draw only the lines between facts, which with real relationships is a scatter of short chains. It now draws a hub for every person, place, organisation or thing that two or more memories mention, with the memories around it, tinted by namespace so health, kitchen and politics form their own regions, and the relationships (updates, contradicts, related) on top. Tap a hub for everything about it; tap a memory for what it mentions and what it relates to. The hubs come from the name-finder's output stored with each memory, which syncs and is backed up, so the map is the same on every device and grows as you talk.
- **The Einstein demo rewritten for the memory system of 24 October.** The demo was a SQL file from the first memory system: paragraph memories and six link types, 98 of whose 101 links had been silently failing the four-type check since the 23 October migration, so it loaded as 59 memories with three links. It is now a table in the code (`einstein_demo.rs`): 58 messages Einstein might have typed, the 67 facts the extractor would have kept from them (third person, dated, with their named things), and 68 links of the four kinds the app makes, including "updates" chains (patent office → Berlin → Princeton), one contradiction with its "resolves" explanation (the pacifist and the Roosevelt letter), and sibling facts from one message. Embeddings are made on load. On a map with fewer than 200 memories a person, place or thing becomes a hub at two mentions instead of three.
- Map text is drawn in screen pixels, so names stay crisp on the Linux desktop (WebKitGTK spaced the letters wrongly once zoomed in); memory dots never shrink below a couple of pixels when zoomed out.
- **Recall reads the question's topic and words, not only its meaning and names.** "What can you tell me about my family?" returned none of the Einstein demo's family facts: the word "family" is in neither "Albert's parents were Hermann Einstein and Pauline Koch" nor its names, and on meaning alone the fact scored under the line. The search now also reads the question for the namespace its words point at (family, health, kitchen, work …) and matches its content words against the tags the extractor put on each memory, and adds both to the score. Both signals were already stored on every memory; neither was read at recall. Measured on the recall bench (`labs/recall_bench`, hint bench, 2026-11-04): on a real database of 661 memories the tag match lifted seven of 46 questions ("What is my mailing address?" from 22nd to 2nd, "How old is my house?" from 33rd to 5th) and cost one a place; the namespace nudge is what brings the demo's family facts back (not returned → 2nd). Weights: namespace 0.05, tags 0.25, chosen because a larger namespace weight pushed a health memory past the cloud limit for a question that read as kitchen.

## [0.9.6] — 2026-11-02 <!-- branch local-model; the 27 Oct pre-release was 0.9.6-beta5; entries for 10-26/27 drafted by Claude, for Matt's review -->

### Since the beta 5 pre-release (27 October)

- **Hands-free works after a reboot or an update without opening the app first.** The wake-word service starts on its own in both cases, and the native answer path then found no API keys and no model, because only the app's screen loaded the settings file; the phone said "Zynkbot couldn't get an answer, check the API settings". The hands-free path now loads the settings file itself.
- **"Updated" notice with Undo.** When a memory replaces an older one on its own (cloud models decide this themselves), the line above the message box now stays for 30 seconds and carries an Undo button that puts the older memory back as current, keeping both. Before, the line faded after 12 seconds and could only be dismissed.
- **Two first-run texts corrected.** The local-model notice said replies take half a minute to a minute on a phone; it now says a few seconds. The chat page's introduction names all four buttons under the box (KB, paper clip for a file, picture for a photo from the gallery, camera) and no longer suggests telling Zynkbot about dinner, which the Kitchen kit will cover.
- **"Hey Zynk" answers only a voice it has been taught.** Until the phone holds a voice profile that passed its test, a wake is ignored, and switching the wake word on opens the teaching window: say "Hey Zynk" twenty times with the Voice page open and the TV off. A wake counts toward the twenty only while the page is open, so a television cannot fill it while you are away. The profile then travels to your other devices with the API keys and goes into the cloud backup, so a fresh install restored from the cloud wakes to your voice without teaching again. The profile that used to be built into the app (one person's voice, keyed to a user id that a fresh install changes) is gone: after the fresh installs of 2 November every phone was back to answering the television.
- **Voice page, the command list:** each clock command now names the other ways to say it ("how much time is left", "what alarms", "pause" and "clear" for the stopwatch, "wake me up at"), the no-am-or-pm rule for alarms, and that alarms are on the phone only.
- **The cloud backup carries your API keys.** The provider keys, model choices and web-search settings go into the encrypted backup with the memories and conversations, and a restore puts back any the device does not have. The storage settings and the backup key are not included: both are needed to reach the backup in the first place.
- **Restore from the cloud backup shows up after a fresh install.** Restored memories and conversations were written under the user ID they had when backed up; a fresh install has a new ID, so the app showed nothing after "restored 851 memories". Every restored row now belongs to the user doing the restore.
- **The downloaded Zynkbot model is selected on its own** once the first-run download finishes on a computer. Before, the placeholder choice saved at first start was kept, and the model had to be picked by hand on the Current Model page.
- **Sophro is the Zynkbot model.** The first-run offer, and the Download button on the Current Model page, now fetch Sophro-4B-memory-v1 (Qwen3-4B-Instruct-2507 fine-tuned on memory extraction, Q4_0, 2.4 GB) from Hugging Face (huggingface.co/GenerallyTso/Sophro-4B-memory-v1), checksum verified. Beta 5 fetched the plain Qwen3-4B file from Hugging Face.
- **Memory Manager shows the done mark, and the ID on every row.** The command that fills the list returned a record without the done/replaced field, so a plan already marked done still read as a passing fact and offered Keep, on every device. Each row now carries its number (#3291) before the date, and the Keep button reads "Keep as a long-term memory".
- **The voice profile no longer learns from the television (KI-103).** A wake that ends in a spoken answer counts as the owner's voice for training only if the owner check scored at least 0.80; clock commands count at any score. Six TV voices passed the 0.50 line in one morning and two of them were about to be trained as the owner.
- **A hands-free line keeps its label when it syncs (KI-104).** The synced message row now carries how the line was entered, so a wake-word turn from the phone no longer shows up as typed on the desktop.
- **Web search answers stream.** A cloud model's own search (Claude, OpenAI, Grok, Mistral) now sends its answer word by word as it is written instead of all at once after the searches; the sources still attach at the end. Measured first word: 3.5 to 11 s depending on the provider.
- **The waiting bubble says what it is waiting for** ("Looking through your memories…", "Reading the page…", "Searching the web…", "Waiting for Claude…") and the log records the time to the first word of every reply.
- **Pictures stay with the thread while it is open.** The newest three pictures go back to the model with the history, so it can compare two photos sent in different messages; after a picture message the model writes one line about what the picture showed, kept under the message in the thread.
- **Pictures stop travelling once the thread moves on.** The newest three go back to the model only while the last picture arrived within the previous two turns, all or none, so a comparison never sees one side only; after that the one-line records in the text carry on alone. A picture turn the backend refused (a local model, say) is never re-sent: on 1 November two refused pictures went to Claude with the next one and it described the wrong picture. The prompt now also says "this picture" means the one sent with the current message.
- **A local model asked about a picture** now says "This local model can't read pictures. Switch to a cloud model (Claude, OpenAI, Grok or Mistral) for this question."
- **Conversation History search shows why a thread matched.** Results come as one list, threads whose title contains the search text first, then by date; under each result is a line of the newest message that contains the text, with the text in bold. Before, a search for "business" led with five pinned or recent threads that mentioned it in passing, above the thread named for it.
- **Knowledge Base page: Sort (Name, Size, Newest) and a Find box** above both lists, the same controls as the ZynkLink file browser, which gained the Find box too. File names wrap instead of being cut off, and the file type (DOCX, PDF, …) is shown on the line under the name.
- **Memory Manager (desktop): the Storage panel opens under the buttons** instead of beside them, where it squeezed the title and buttons into a column.
- **Containment Mode drop-down list was white on white on Linux**, fixed.
- **Child mode says which model it is really using.** While Child mode is on, the Current Model row and page read "… · Child mode uses OpenAI", the page explains that every answer goes to OpenAI and the choice is kept, and the other providers are dimmed. The row used to keep saying Claude.
- **Conversation History:** a pinned thread is listed under Pinned and under its date, so one used today is also found under Today. A thread opens at its last message, and Resume lands the chat on the last message (the old code scrolled to an element nothing has, so a resumed thread stayed at the top).
- **Cloud models recall more.** Memory search returns 30 instead of 15 and the prompt holds 30 instead of 20 (local and on-device limits unchanged).
- **Settings file could be cut to one line when the app was killed while saving (KI-100), fixed:** the `.env` is now written atomically with a `.env.bak` beside it, a failed read is never treated as an empty file, and at startup the app puts back any key it holds in its own sync records that the environment lacks.
- **Dictation uses `gpt-4o-mini-transcribe`** (was `whisper-1`) on phone, Linux and Windows, and logs how long each transcription took.
- **Live dictation on the Linux desktop (OpenAI engine):** words appear in the composer as you speak, over OpenAI's Realtime transcription connection; the upload-after-stop path remains as the fallback (`DICTATION_STREAM=0`, no key, or a connection failure). Phone and Windows paths still upload after you stop.
- **The model format is read from the model file** (its declared architecture) when the file name says nothing, so a renamed or fine-tuned model gets the right chat markers.
- Conversation History: the section headers (Current thread, Pinned, Today, Yesterday, This Week) have their own colours.
- **Pinned conversations sync** between devices (migration 0025: `pinned_at`; the newest change to a pin wins everywhere).
- **One shared conversation across devices.** The thread any device wrote to last is the current one on all of them: a device lands in it when it is brought back to the front, when the app starts, or when a sync brings news and the device has been idle 45 s; it never moves while you are typing, waiting for a reply or have a file attached, and "New" is respected until another device writes after it.
- **"Last synced" in the sync panel**, per device: how long since a round finished cleanly, in amber when the device is online but nothing has synced for five minutes.

- **Live dictation on Android (OpenAI engine):** words appear while you talk, in stretches after each pause, instead of after the stop button.
- **Conversation modes:** a drop-down beside the thread title (Tool, Debate, Premise, Editing) puts one short instruction block in front of the prompt for that conversation; a help line under the title says what the mode does. Checked case by case against Claude on 2026-10-29 (`mode_probe`): Editing and Debate change the answers clearly; a Companion mode was tried and folded into Normal, whose voice now also says direct, no cheering on, no therapy language.
- Message rows: on wide screens the Copy / Edit / Report / Read aloud buttons sit on the name line instead of a row of their own, and the padding around each message is trimmed; an exchange is about 80 px shorter. Phones keep the buttons below the text.
- Desktop dictation (OpenAI live): after Stop the app waits up to 8 s instead of 3 s for the transcript of the last words; at 3 s a slow final segment was dropped.
- Desktop: the Ensemble button opens the Ensemble window whatever the current model is; only phones still ask for a cloud model. The window already lists the local model beside the cloud ones.
- Mode menu: the Mode control opens a dark panel drawn by the app, one row per mode with a one-line description, instead of a standard drop-down (whose open list is a native menu on Linux that ignores the page colours and shows no descriptions).
- Memory cards on the desktop: a card hidden by opening the sidebar comes back when the sidebar closes, and the page re-checks for unanswered cards whenever the window regains focus (switching windows does not change page visibility on Linux, so a card could sit unseen until a refresh).
- The hover hint on the message box ("Start with Remember:…") is gone; it was a long light-blue system tooltip over the conversation. The occasional in-app reminder covers it.
- Memory classifier: a passing fact of the same kind now counts as an update (a new parking spot replaces the old one; likewise this week's trip or today's errand), so the older one leaves recall instead of lingering beside the new one. Before, "updates" needed wording such as "moved" or "now".
- "What do I have coming up?": the model is asked to give the date each plan was mentioned, so a weeks-old intention is visibly old.
- **Check-in questions (experimental).** When something you said you would do (an errand, a purchase, a chore) is about to leave memory after its two weeks, Zynkbot asks once, at the start of a conversation and at most once a day: "A while back you said … Did that happen?" Done keeps it as history (shown as DONE in Memory Manager, with a way back), Not yet keeps it two more weeks, Never mind deletes it. Longer-lived plans are never asked about. Switch: System Controls → Experimental → Ask about old plans. Design: labs/check_in. Whether a memory has been asked about travels with the memory, so the question comes once across your devices, not once per device.
- The "View n search sources" list under a searched or page-read answer is saved with the answer and comes back when the thread is reopened or after a restart. Before, the answer stayed and the list was gone.
- Thread title row: the pencil follows the title text; the Mode control is dark and subtle instead of a white box with grey text.
- **One shared conversation, follow-up:** a device touched just before another device wrote now catches up once it has been quiet for 45 s (before, it never did until the app was reopened).
- Phones: a small line under a picture in the chat says it can be held to save it to the gallery.

- **ZynkLink file browser:** files in your own share folder can be removed or moved (desktop: save dialog; Android: the system picker); a Sort row (Name, Size, Newest) above the list, remembered; the download cancel button is labelled "Cancel"; "Browse shared files on this device" looks like the other buttons.
- **Keys page:** each provider group folds; closed on open, the header still says whether the key is set.


### Timer, alarm and stopwatch (Android; branch `timer`, 2026-10-25)
- Zynkbot runs its own timers and alarms instead of handing them to the phone's clock app. They ring with the screen off or the app closed (the fix for a timer that was confirmed but never rang, #29), say what they are, and ring for 30 seconds unless stopped by "Hey Zynk", the Stop button in the app, or Stop on the notification. Several at once, each with a chip above the message box and a notification, both with Cancel. New commands: "check timer", "stop timer" / "cancel timer" / "cancel the ten minute timer", "cancel alarm" / "cancel the 7 30 alarm", "check alarms", "stop stopwatch", "reset stopwatch", "check stopwatch". Needs Android's "Alarms & reminders" switch for Zynkbot, offered on the Voice page.
- The desktop app has the same timer and stopwatch inside the app (rings while the app is open); alarms are phone-only.
- Hey Zynk comes back on its own after a restart when it was on (Voice page: "Start listening when the phone starts"); if the phone refuses, a notification offers a tap.
- The hidden MEMORY marker at the end of a cloud reply is never shown or spoken, even when the model glues it to the last sentence.
- Coming back to the app from another app no longer brings the keyboard up.
- System Controls has a "Help and documentation" row.

### Memory (pipeline rewrite, 2026-10-24, branch `memory-types`)
- Your message is no longer stored as a memory. Zynkbot now takes the personal facts out of it, up to three per message, each as its own memory in the third person with a title and, when you said one, the date it happened. What you actually said is kept with each fact and shown in the Memory Manager and to the model.
- How it decides: a cloud model ends each reply with a hidden yes or no on whether the message held anything to keep; on yes a separate background call lists the facts. The on-device model is not asked for the yes/no (a small model answers that and nothing else) and goes straight to the fact call, which answers "none" when there is nothing. "Remember:" still stores your words exactly as typed.
- Facts from one message are linked to each other, and when they are recalled together the model sees the message once with its facts underneath, instead of the same quote repeated.
- Quick follow-up questions no longer lose the previous message's memories: the background work is a queue that runs in order when the model is idle, waits when you are talking, and survives a restart.
- Guards against invention by small models: a fact that shares no word with your message, a restatement of a fact already taken from it, or a near-duplicate of one is dropped; at most three memories per message.
- On the phone with the device model: the prompt it reads is cut down (8 recent messages of 400 characters, 4 memories of 300, 85 words of instructions), so the first answer in a thread takes 10–20 seconds and later ones under 10; the Memory Manager says that memories from the device model take minutes to appear.
- Junk memories that the old pipeline had stored from raw messages and hands-free turns are gone from the developer's database; nothing in the app deletes yours. The Memory Manager is the place to review them.

### Memory, continued (2026-10-26 and 27, branch `memory-types`)
- A memory card (a contradiction, or "is this an update?") is kept until it is answered: it shows on the next open or return to the app, and the phone posts a notification "Zynkbot has a question about a memory" when the app is off screen.
- Passing facts expire: a parking level, an errand, a trip, this week's mood leaves recall two weeks after its day. It stays in the Memory Manager tagged EXPIRED with a Keep button. A memory line in the prompt carries the day the thing happened when that differs from the day it was said.
- The Memory Manager groups the facts from one message under "What I said", with the day above; tap the quote to read the whole message; the message is editable from any of its facts.
- Translate, rewrite, reprint and proofread requests store no memory.
- Names come out cleaner: the fact prefix "User", stray function words ("of", "is") and glued word fragments no longer appear in a memory's names.

### The Zynkbot model at first run
- A fresh install offers the Zynkbot model (Qwen3-4B-Instruct-2507, Q4_0, 2.4 GB) as a download at the end of setup, on the phone as well as the desktop, with a progress bar and "Later". The download resumes where it stopped if the app was closed, and the file's checksum is verified before it is used. "Later" leaves a Download button on the Current Model page.

### Zynkbot's own guides
- A question about Zynkbot itself (pairing, Ensemble, permissions, what a button does) is answered from the built-in user guides, which are indexed on the device. Dictation's "zinc sync" and "zinc link" count too. If the guides do not cover it, the answer says so instead of guessing.

### Web search
- Where a search goes now depends on the model you are using. With a Claude, OpenAI, Grok or Mistral key, the search runs through that provider's own web search tool on your key, and the reply is that model's answer with the pages it used under "View sources"; the provider bills it per search. With a local model, results come from a Brave Search key or a search server address set in Keys and servers, or from DuckDuckGo with neither. The search card, and the hands-free search, work as before.
- DuckDuckGo's "prove you are human" page is reported as a temporary block instead of "no results"; searches are spaced a few seconds apart, and a known block is waited out.
- A searched answer is saved into the thread like any other reply.

### Reading a page you point at
- A web address in your message makes Zynkbot fetch that page on your device and answer from its text, with the page under "View sources". No search involved; works with every model, local ones included. A page that cannot be read is reported as such.

### Documents
- Word documents, both .docx and the older .doc, can be added to the Knowledge Base and attached to a message; the words are read, not the formatting.

### Timer and alarm fixes
- "Set an alarm four eight fifteen" (dictation's version of "for") sets 8:15; a time with no am or pm means the next 8:15 to come; "set it for 8:15" after "am or pm?" works; "alarm 4 15 pm" is 4:15 PM.
- An alarm the app set is no longer disowned by the model a moment later ("I can't set alarms"): the model now knows the app's own clock did it.

### Privacy
- Deleted conversations and memories are overwritten in the database file at the moment of deletion, not left in free space until the file is compacted.
- A hidden "MEMORY: no" line no longer reaches the screen under a web-search line.

### Chat prompt
- Zynkbot may now ask first: if one or two missing details would change the answer, it asks for them briefly instead of guessing; otherwise it answers and says what it assumed. In testing before 1.0.

### Cloud models
- When Anthropic or OpenAI reports a problem inside the reply stream (overloaded, rate limit), Zynkbot now shows that message instead of an empty bubble. Until now the error was dropped and the reply came back blank; on 2026-10-21 that happened four times in a quarter of an hour. Anthropic overload is retried once after three seconds before the error is shown.
- An empty reply from any model is shown as an error ("returned an empty reply. Try again"), never as a blank message.

### Containment
- The word lists behind the pattern check match whole words only. "something" no longer counts as "meth" and "begun" no longer counts as "gun"; a message about posting a plush toy was flagged as a harmful instruction request on 2026-10-21.

### Dictation
- Live text: with Vosk (offline) dictation, the words appear in the message box as they are recognised, at the spot where the cursor was when you tapped the mic; the finished transcript takes their place. Android and desktop. Whisper (OpenAI) still shows its text only when you stop.
- A Copy button appears in the message box whenever it has text, for using Zynkbot as the dictation tool and pasting the text elsewhere. A Clear button beside it empties the box.
- Desktop (Linux and Windows): Vosk closes an utterance at a pause of about a second, and the desktop code read back only the last one when you stopped, so the words before a pause could be lost. Every finished utterance is now kept and joined.

### Web search
- What the model wrote around its search request is kept, whichever side of the request it wrote it on. Until now everything after the request line was dropped, and GPT had started putting the request first and the answer after it, so the answer the user watched appear vanished when the search ran.

### System Controls
- One section per page: the sidebar is a list of buttons (Getting Started, Containment, Current Model, Voice, ZynkSync, ZynkLink, Knowledge Base, Snap-ins, ZynkCluster) and each opens a single page that covers the sidebar. Getting Started stays at the top until onboarding is done, then drops to the bottom; a checkbox on its page pins it back.
- The contradiction window's explanation box has a dictation button.

### "Hey Zynk" on Android
- Turning the toggle off and on no longer kills the listener: the models are loaded safely against a stop or a second start arriving mid-load (KI-097), and a resume after a pause reloads them if a stop took them away.
- The listener no longer dies after a false wake (KI-096): two paths could restart it in the same instant, the second stream was taken for another app's recording, and both were stopped with nothing to restart them. Restarts are now one at a time, and a once-a-minute check restarts a listener that is off for no reason.
- Microphone control rebuilt (step 1 of the plan in the 2026-10-20 audit). The listener service owns one microphone stream and one state: off, loading, listening, dictating, turn (chime, thinking, speaking), paused for another app. The wake detector, the hands-free dictation, the assistant session's dictation and the spoken reply take that stream in turn instead of each opening their own recorder, so the fourteen separate start, stop and re-arm paths that collided (KI-096, KI-097) no longer exist; every one of them is now an event into a single state machine, with a unit test (the first Kotlin test in the project). The once-a-minute check stays as the net. The mic button in the app keeps its own stream until step 2.
- The wake-word verifier was learning the television. Every wake the model dismissed as "not a request" was being filed as a real wake (the "handled" result was read as "spoken"), so a phone sitting by a TV trained its voice profile on the TV: 26 of 74 wakes on the Pixel on 2026-10-20. The label is now decided in one place: a spoken answer or a clock command is real, everything else is false. Because the clips already on the phone cannot be sorted afterwards, the first start of this build clears them and the profile built from them, once, and collection starts over. The phone trains itself again after 20 real wakes.
- The verifier can now only get better or stay the same. Its training set is cumulative: when old clips are pruned to save space, a labelled clip's features and label stay (about 2 KB each), so a retrain never trades last week's negatives for today's. And a retrained profile replaces the one in use only if it is at least as good on clips it did not train on (five-fold held out, within one point on both rates and no drop in their sum); otherwise the old profile stays and the log says why.
- A hands-free transcript the containment guard flagged is no longer read aloud as a warning: a "not a request" verdict carries no warning, and the guard's banner is never spoken.
- A wake followed by silence closes after 6 seconds instead of holding the microphone for 30.
- A detection while the phone itself is playing sound (a notification tone, an app's "boing", a video), or in the second after, is ignored. An echo canceller is requested on the microphone stream; the log says whether the phone enabled it. Trade-off: "Hey Zynk" does not wake the phone while the phone is playing music.
- A detection with no human voice in the previous 2 seconds is ignored (Silero VAD, a 2.3 MB pre-trained speech-or-not model, MIT licence). With no voice for 2 seconds the wake-word models are not run at all, which also saves battery.
- A quiet voice from across the room is no longer thrown away: the old "too quiet" rule (−46 dBFS) rejected two real wakes at 0.99 confidence on 2026-10-19. With the speech gate deciding whether a voice was present, the level only has to rule out true silence (−65 dBFS).
- The personal verifier is trained on the phone from your own wake clips, the way Siri keeps learning your voice: every answered wake is a positive example, every fruitless one a negative, retrained as they accumulate. Nothing leaves the phone. It logs its opinion ("verifier would reject") until its held-out numbers clear the bar (at least nine in ten of your own wakes kept and nine in ten of the false ones stopped), then enforces on its own, and a later retrain never switches enforcement off. It is a noise and TV filter, not a voice lock.

## [0.9.6-beta4] — 2026-10-17 <!-- branch sync-rebuild, merged into v1 2026-10-16; text reviewed by Matt 2026-10-16 -->

### ZynkSync, rebuilt (memory sync between your own devices)
- Every change (a memory added, edited or deleted; a message; a thread renamed or deleted; an API key) goes into a queue on the device that made it, and each paired device takes the queue from where it left off. There is one way for a change to travel; the old push-and-compare paths are gone.
- A change reaches the other devices within seconds. The 60-second cycle stays as the safety net.
- A device joining the network receives everything in slices, and what is written during the catch-up still arrives.
- A device that was away catches up when it returns, even one away longer than the queue keeps (7 days): it gets a full re-send, and nothing doubles.
- Deletions win: a memory deleted on one device stays deleted everywhere, a restore from a cloud backup leaves deleted memories deleted, and a thread deleted on one device closes on the others where it was open.
- Copies of one memory that existed on two devices before the rebuild merge into one instead of doubling.
- API keys and the backup key travel the same queue. The newest save wins even when one device's clock is wrong (KI-081).
- A joining device and the host's other devices see each other at once, no restart needed (KI-075). A removed device that re-joins gets a full catch-up (KI-095).
- A message meant for one device is refused by any other (KI-053). A wrong pairing code says so: "Invalid or expired pairing code".
- Restore is one button and restores memories from the cloud backup, nothing else. A reinstall is a new device and pairs by code. (An earlier design of 2026-10-02 carried the device identity in the backup so a reinstall was the same device; it was withdrawn on 2026-10-08, KI-092, before this beta. This line was wrong until 2026-10-27.)
- ZynkSync panel: Refresh shows it was pressed, and the per-device ✕ is a labelled Remove button.

### Android
- Back backgrounds the app instead of killing the sync server (KI-077). Peers reconnect after a restart.
- The app asks once for the battery-optimisation exemption, from its second start (KI-087).

### Voice
- Hey Zynk, Android: the voice check that runs after the wake word fires (the personal verifier) now enforces on its own. A profile the phone trains from the owner's wake clips is switched on when, tested on clips it did not train on, it keeps at least 90% of the owner's wakes and stops at least 90% of the noise, TV and other-voice clips; a retrain never switches enforcement off. The built-in profile is a new one in the shift-tolerant format (version 3) for the developer's phone, built from 45 wake clips against 110 noise/TV clips and 27 of another person saying the wake word: held out it kept 41 of 45 and stopped 124 of 137. It is a filter, not a lock.
- Hey Zynk, Android: teaching it your voice. With the wake word on, a card on the Voice page has a Start button: say "Hey Zynk", wait for the count to move, say it again, twenty times. Each one only chimes. Until the twenty are in, "Hey Zynk" answers nothing; Pause stops it counting as well, so a television cannot add to the twenty while you are away. The count is kept across app restarts. Start and "Teach again" first show what teaching does and that it keeps learning afterwards; "Teach again" also says it clears the clips already on the phone. "Send my wake-word clips" lights up once a taught set is on the phone, for a tester who is asked to send theirs. At twenty the phone trains its personal voice profile from those clips and switches it on if it tests well enough (see above). "Teach again" starts over, clearing the phone's earlier wake clips and its own profile. Until now the phone only learned from wakes that ended in a spoken answer, and a wake you tapped away was filed as "not me", so there was no way to teach it on purpose.
- Hey Zynk, Android: the speech gate (the check that someone is talking before the wake model runs) recovers from an error instead of switching itself off for the rest of the run. The error came from the detector being reset from another thread mid-chunk; the reset now happens on the audio thread. On 2026-10-21 the gate was off for twenty minutes without anything in the log but one line.
- Timers understand spoken fractions ("two and a half minutes", "half an hour"). A misheard word between "timer" and the number no longer loses the timer (KI-093).

### Logs and settings
- Every printed line also goes to logs/zynkbot.log on disk, rotating at 5 MB. Problem reports include it (KI-082).
- Windows: a saved local model path no longer hides the cloud models after a restart (KI-083).
- History panel: a crash in the production build when sync updated the list (fixed).

## [0.9.6-beta3] — 2026-09-22 <!-- branch v1, started 2026-09-15; Link and Windows lines drafted by Claude 2026-09-21, review wording -->

### Desktop and phone
- A phone with only a cloud API key answers typed messages from the first one. The fresh-install placeholder "local" was kept as the model choice on a phone whose key was typed in by hand (a pushed key refreshed the choice, a typed one did not), so every typed message failed with "Local models not supported on Android" while "Hey Zynk" answered normally. Typed chat now falls back to a provider with a key the way hands-free always has, and a phone no longer stores "local" as a choice (tester, Pixel 7a, 2026-09-22).
- API Keys: once a key is stored, the provider button reads "View plan" and opens the provider's plan/billing page (it said "Get Key" and opened the key page whether or not you had one).

### Android voice
- A hands-free answer that came from a web search shows the same "View n search sources" drop-down under it that a typed search gets; the links were only described in the spoken answer before (2026-09-22).
- A hands-free question that needs a web search always gets one now, no confirmation step. There was never a way to say "yes" to "want me to search?" by voice, so a spoken "yes" was heard as a new, unrelated question (GitHub #26). The "Auto-execute in voice sessions" toggle this used to depend on is removed; it no longer had anything to control.
- Hands-free web search: the search fetches its three source pages at once instead of one after another, and says "Let me check that" as soon as it starts. The whole round trip used to be silent and could run past a minute (tester report, 2026-09-20).
- A hands-free listen ends when the room falls well below your own speaking level, not only when it falls to the pre-speech floor; a room that settled at a steady murmur after you finished kept the recording running to the 30 s cap. The level is logged every 2 s while listening.

### Memory
- The "Remembered on request" filter in the Memory Manager now shows the memories stored with "Remember:"; it had matched nothing since the feature shipped (KI-059).
- A memory can no longer be given a date in the future (a memory from 9/5 was filed under December, KI-066).
- About me says how many memories have no date and so are not on the timeline.

### Android voice (tester report)
- "Set a time for five minutes" sets a timer: dictation often drops the r in "timer" (GitHub #29).
- The share folder has an "Add file" button on Android. Files placed in `Download/ZynkbotShare` by other apps are invisible to Zynkbot under scoped storage; the picker copies the file in. The Kotlin side existed, the button did not.

### Everything
- The app now starts in Sovereign mode, not Guardian. Guardian's blocking is a demo of a safety layer, built on a classifier not tuned for real conversation; a new user's first hard block from it was a bad first impression for a feature that exists to be shown, not to gate real use. Sovereign warns on the same triggers instead of refusing. Child and HIPAA modes are unchanged and still opt-in.

### Chat
- You can message your own devices. Any device paired for sync now shows a Chat button in ZynkSync settings; a message to it travels over the verified sync connection, so a note typed on the PC arrives on the phone with no link pairing. Messages to another user's linked device work as before.

### Chat
- Every reply has a 🔊 Read aloud button next to Copy and Regenerate; tap again to stop. Uses the same voice as spoken replies, so it needs an OpenAI key.
- When the model answers and then runs a web search on its own, its first answer now stays on screen and in the history as its own message, and the searched answer appears beneath it. It used to be replaced.
- Resolving a memory contradiction closes the dialog the moment you confirm; the resolution runs behind it. It used to hold the dialog for the whole resolution, including a 10-second timeout for every paired device that was unreachable. The blocking pop-ups it showed are a short notice at the bottom of the window now.

### Android voice
- In-app dictation lets go of the microphone on every failure, not only on a clean stop. A dictation that broke mid-recording kept the microphone, and the wake-word listener, which pauses whenever anything else records, stayed deaf until the app was restarted (Pixel, 2026-09-19, twenty "Hey Zynk" attempts ignored). The listener also resumes on its own after two minutes paused, whatever is still recording.

### Link
- A file added to a shared folder shows up on other devices at their next Refresh. The list served to other devices was rebuilt only when the sharing computer opened its own ZynkLink menu, so two images moved into the laptop's folder stayed invisible from the desktop through any number of Refreshes (2026-09-22).
- The Refresh button shows its own status ("Refreshing…", then "✓ Refreshed") instead of a message at the bottom of the panel that vanished after two seconds.
- Files shared from a Windows computer are listed with forward slashes. A file in a subfolder was recorded as `sub\file.txt`, which Linux and Android read as one oddly named file rather than a file in a folder (found in the laptop's share manifest, 2026-09-21).
- Android: Zynkbot is now a location in the phone's Files app, beside Downloads and Drive, and appears in every app's Share menu. Anything put there, by Share, by moving it in Files, or with ➕ Add file, is shared with linked devices, and downloads from linked devices land there. Until now the share was a folder under Download, and Android hid every file another app put in it from Zynkbot (KI-015). Files Zynkbot owned in the old folder are moved over once.
- Android: after downloading an image from a linked device, Zynkbot offers to add a copy to the photo gallery (Pictures/Zynkbot), since the new location is not a media folder.
- Link: a file sent to the Knowledge Base from a linked device now shows "Indexing n / N pieces" after the transfer, and is marked done only once it can be asked about. On a phone a large PDF indexes for minutes after the transfer bar fills; before, the bar said finished while chat silently waited on the indexing.
- Link: the "Shared With Me" list asks every linked device at once and waits at most 5 seconds for each, instead of one device at a time with a 60-second wait; a linked device that is switched off no longer holds the list back for a minute.
- Android voice: strict mode is off. After three wakes that did not end in an answered question it demanded a level of confidence a real "Hey Zynk" rarely reaches and the phone went deaf for ten minutes. A wake that ends in an answer, spoken or on screen, now counts toward the "Send my wake-word clips" total.

### Windows
- Knowledge Base: deleting a file now waits for your answer. The confirmation used the browser's own prompt, which on Windows returns "yes" before the dialog appears (KI-047), so the file was deleted first and Cancel could not stop it.

### Sync
- A desktop's conversation history now reaches the phones. The "sent up to here" marker for history lived in memory, so every app start re-sent the whole history in one request, the phone rejected it as too large, and the backlog was silently dropped. The marker is now stored per peer and moved only once the peer has accepted the push; a push carries at most 300 messages, so a large history arrives over a few sync cycles (KI-068).
- Internal: the shared peer-to-peer layer (identity, certificate, HTTPS server, pinned client, device registry, presence, peer verification) is its own module, `transport`. ZynkSync, ZynkLink and ZChat are now three services on it, each registering its own routes and owning its own tables. No behaviour change; the two-peer harness is the check.
- A device that had never generated a pairing code had no record of itself, so every sync it started failed while recording the sync time (foreign-key error). Found by the new two-peer sync test harness; the device now records itself when its server starts.
- On the first sync between two devices with no memories, conversation history was never sent (the code returned early as "nothing to sync"). History now moves regardless.
- Pairing accepts `host:port`; the sync port is defined once and a peer's port is always taken from its stored record.

### Android voice
- The wake-word verifier can be read from the app's data folder (a personal profile no longer needs a release), understands the new position-independent profile format, and a profile marked for "whoever owns this phone" enforces without knowing the user id.

## [0.9.6-beta2] — 2026-09-14 <!-- drafted by Claude 2026-09-14 from a tester's history report -->

### Conversation history
- "New" starts a new thread. It used to empty the screen and keep the same thread, so everything said afterwards — typed or hands-free — was appended to the conversation the user thought they had left, and History showed one thread holding several conversations with no previous one to go back to.
- A thread appears in History as soon as its first message is sent, under "Current thread", instead of only after the first reply had finished.
- Threads can be renamed (pencil next to the pin). A blank name goes back to the automatic one. The delete × in History is larger and easier to tap on a phone.
- Message counts were 2 short on every thread (a one-exchange thread read "0 messages"); counted correctly now, and existing counts are repaired on first start.
- Android: a hands-free exchange that finished while the app was in the background is shown in the chat when the app comes back to the front.

### Android stability
- The personal wake-word verifier no longer enforces for anyone (it still scores and logs, and clips are still collected): in use it rejected most of its owner's real "Hey Zynk"s. It returns once retrained.
- Fixed a repeating crash ("Unable to start service SyncForegroundService") when Android restarted the app's sync service after reclaiming memory: the restart happens with the app in the background, where a foreground service is not allowed, and the refusal was not handled. The service now declines such restarts instead of crashing (reported by a tester on Android 17, reproduced on a Pixel 10 Pro XL, 2026-09-14).

## [0.9.6-beta1] — 2026-09-13 <!-- draft by Claude 2026-09-09, extended 2026-09-13 after the four-device test run; review wording -->

### Android voice
- Every "Hey Zynk" now runs natively through the Android assistant role: chime, Z overlay, tap-Z-to-cancel, Stop, replies spoken with the built-in voice and joined to the current thread. The old in-app wake path is gone.
- Timer, alarm and stopwatch by voice, handled by the clock app without a model call; stopwatch falls back to opening the clock app.
- Fewer false triggers: silence gate, back-off after repeated fruitless firings, faster close when nobody speaks, a default-deny instruction for TV and fragments, and a personal verifier trained from the owner's own clips (enforcing on the developer's phones; off with clip collection on for testers).
- The personal wake-word verifier enforces for the user it was trained on (by user id, which survives reinstalls) and only logs for anyone else.
- When Android refuses the in-app assistant-role prompt (seen on a GrapheneOS Pixel, Android 17), Zynkbot opens the system's assistant picker instead.
- The Vosk/Whisper selector applies to hands-free too; Whisper falls back to Vosk.
- "Remember colon …" saves a fact word for word by voice; Vosk's misspellings of "colon" are accepted.
- Chime and spoken replies use the media volume.
- A hands-free listen may run up to 30 seconds (was 12), long enough to dictate a paragraph.
- Wake word is opt-in (off by default) with the battery and false-trigger facts stated on the toggle.
- The detector skips its models while the room is quiet (below −52 dBFS for 2 s): an overnight run had it working at full rate under the screen-off wake lock and drained a Pixel.
- Coming back from the assistant-settings screen no longer leaves a black screen until the first tap (three attempts; the last one verified on stock Android and GrapheneOS).
- First-run fixes on Android: a startup deadlock, the assistant picker, keys pushed from another device showing without a restart, the name asked twice, and the desktop's model-download prompt no longer offered on a phone.
- The screen-off path (used when the assistant service is not bound) now plays the sent tone *before* the round trip, listens up to 30 s, and keeps the detector paused until the reply has been spoken — it used to hear the phone's own answer and fire on it.
- The first spoken line after the text-to-speech engine connects is no longer swallowed (GrapheneOS engine).
- "Play a tone when a trigger hears nothing" toggle in Voice Settings, off by default: a false trigger costs one chime and then silence.
- When the wake word is being cautious after repeated empty firings and drops a plain statement, it now says "Were you asking me a question? I'm only answering questions for a few minutes" instead of nothing.
- Whisper dictation in a noisy room: the silence detector follows the quietest level of the last two seconds, so an air conditioner no longer keeps it recording to the 30 s cap.
- Phones without a trained voice profile keep the 60 newest wake clips (20 with one), and Voice Settings has a "Send my wake-word clips" button with a live count that lights up at 30 real clips and hands a zip to the share sheet — nothing is sent by the app itself. An answered question labels its clip as real, not only clock commands.
- The personal verifier's threshold is 0.55; the shipped profile enforces for its owner only.

### Desktop
- Every "are you sure?" prompt is a native dialog on all platforms. On Windows the browser's own prompts were being skipped as if answered "yes": the Einstein demo loaded and Clear All deleted 59 memories with no question asked.
- Ollama is detected on startup and when Settings opens (running / installed but not running / not installed), with the live model list; the Ollama command is found in its standard install locations even when the app was launched with a minimal PATH.
- Paired phones always get the model selected on the desktop through the Ollama proxy; the phone no longer chooses, and custom-endpoint settings are no longer pushed between devices.
- OpenAI's "-pro" models are no longer offered (they are not chat models and returned 404); selecting text in a dialog no longer selects the page behind it; one close button per dialog.
- History shows the current thread first; the empty knowledge base offers "Add files"; the safety classifier fails open on very long input instead of falling back to keyword matching.

### Windows
- Offline Vosk dictation works on Windows: the installer carries the Vosk library, its runtime DLLs and the model. (Previously compiled out; Whisper was the only option.)
- The installer now installs per machine, under `C:\Program Files\Zynkbot`. The per-user location it used before was the app's own data folder under a different letter case, so program files sat beside the database and models. The uninstaller never deleted user data, but an older installer will quietly add a second, per-user copy next to the fixed one — remove it from Settings → Apps if you installed an earlier beta.
- The uninstaller's "delete all data" also removes the WebView profile that had let a "fresh" install inherit old preferences.

### Build and release
- The release workflow builds and signs the Linux (.deb, .rpm, AppImage), Windows (NSIS) and Android (APK and AAB) packages on a tag, and can be run by hand without one; Linux and Windows packages carry the Vosk library and model.

### Reporting
- Problem reports no longer mask ordinary file paths (the base64 pattern matched path segments); keys, tokens and pairing codes are still masked.
- With the conversation box unticked, the report's log tail no longer quotes your message, memory titles or the reply (a report on 2026-09-09 still carried them).

### Memory
- Memories carry an event date, a category from a fixed list, tags, tone and named entities from the same call that decides whether to remember; older memories are annotated in the background once.
- "About me" report in the Memory Manager, read from the local database; every line opens its memory; tap a tag to filter.
- Memories from hands-free turns are marked and listed separately.
- After tapping a tag in About me, an "← About me" button on the filter banner returns to the report with the Tags section open.
- Memories stored with "Remember:" are marked when written; a "Remembered on request" checkbox in the Memory Manager shows only them, and About me opens with a "You asked me to remember" section (20 at a time). Memories stored before this build carry no mark.
- Explicit Remember is stored even when it contradicts an older memory; a contradiction no longer blocks it.
- One timestamp format everywhere; duplicate conversation rows removed and prevented.
- Small local models that echo the prompt's headings instead of the memory marker are tolerated: the fact is still stored, the heading no longer leaks into the reply or the spoken answer ("Part 2:" included).
- A request no longer dies silently when a recalled memory holds an emoji, an accented letter or an em dash at a particular position (a byte-based cut in a log line; six such places replaced).
- The model is given the current date and time, so it stops trying to search for the date.

### Sync
- Deleting a stale device entry can no longer knock a live device at the same address off the mesh: removal notices name their target and are ignored by anyone else.
- The Ollama proxy log names the requesting device.

### Knowledge base
- Fabrication guard: the model is told what the search found (real matches, weak matches, nothing) and the reply header says when an answer is not grounded; no memory is extracted from an ungrounded reply.
- Android: Add files through the system picker; "All files access" no longer requested.
- The log names the document, chunk and score behind every knowledge-base answer.

### App
- Report a problem: a local text report (version, build, device, masked log tail, optional conversation) from System Controls or under any reply.
- Pinned threads; the current thread is restored after a restart; renamed peers show their new name; a peer's changed address is learned from its own requests; the backup key travels with "Push to all devices".
- 16 KB page-size alignment (Vosk 0.3.75, ONNX Runtime 1.29); full-screen-intent and photo permissions removed; Google Play readiness plan in the roadmap.
- Continuous integration runs the unit tests, the Tauri command-contract guards and an Android compile check on every push; the Android build compiles without warnings.

### Known at release (see docs/KNOWN_ISSUES.md)
- A device that pairs *after* the keys were saved does not receive them; press "Push to all devices" once (KI-055).
- An Anthropic key created at organisation level needs a workspace; create the key inside a workspace (KI-056).
- A false wake-word trigger in steady noise on the Whisper engine can produce a junk memory; use Vosk, the default (KI-057).
- Reinstalling a phone leaves a stale copy of it in other devices' lists; delete it (KI-050).
- Conversation-history sync can duplicate or skip threads; rebuilt after the beta (KI-028).

---

## [0.9.5-beta1] — 2026-08-23 — Offline Voice Dictation + Stability Fixes

### Highlights
- Offline voice dictation via Vosk ships on Linux (cpal mic capture) and Android (Kotlin bridge + bundled model)
- OpenAI Whisper (cloud) available as an alternative voice engine, selectable in Settings
- Android cold-start black-screen eliminated
- ZynkSync restart crash (port reuse) fixed

### Features
- **Vosk offline dictation (Linux)** — `vosk_desktop.rs` + `cpal` mic capture; transcription runs on-device with no internet required
- **Vosk on Android** — Kotlin bridge in `MainActivity.kt` with bundled `vosk-android` AAR; same command surface as desktop
- **Voice engine selector** — Settings dropdown chooses between Vosk (offline) and OpenAI Whisper (cloud)
- **Cloud backup (R2/S3)** — AES-256-GCM encrypted backup includes memories, conversation history, and embeddings; passphrase-derived key; tombstone-safe restore propagates to sync peers

### Bug Fixes
- **ZynkSync restart crash** — `SO_REUSEADDR` on `TcpListener::bind` (port 57963); rapid stop/restart no longer fails with "address already in use"
- **Android black-screen cold-start** — CSS `html, body, #root { background: #181a20 }` prevents flash before React mounts; React `needsSetup === null` guard shows a loading screen; Android `windowBackground` theme attribute set to match app background

### Internal
- Vosk dependency moved to `[target.'cfg(target_os = "linux")'.dependencies]` — Windows CI no longer tries to link `libvosk.lib`
- `libasound2-dev` added to Linux CI apt-get step (required by `cpal`)
- `build.rs` rpath/link-search block gated to `#[cfg(target_os = "linux")]` — MSVC no longer rejects `-Wl,-rpath` flags
- Release workflow: `prerelease` field set automatically from tag name (`beta`/`alpha`/`rc` suffix → prerelease)

---

## [0.9.3] — 2026-08-01 — Ensemble, Model Picker, and Sync Fixes

### Highlights
- Ensemble Mode overhauled with parallel execution and improved synthesis
- Mistral added as a 4th API provider
- Per-provider model picker — choose which model each provider uses
- Several ZynkSync correctness fixes that were silently breaking contradiction detection and deletion propagation

### Features
- Mistral API support (alongside Anthropic, OpenAI, and xAI)
- Per-provider model picker in Settings — select the specific model for each API provider
- New conversation button
- Ensemble Mode Phase 1 now runs all models in parallel (previously sequential)
- Ensemble Mode Phase 2 synthesis improved: better consensus detection, tighter memory injection, API fallback if local model fails
- GPU conflict guard in Ensemble modal — warns when Custom/Ollama and a local GGUF are both selected (shared CUDA device)
- Live-verified model lists for all four providers
- ZynkLink file visibility and own-share UX polish

### Bug Fixes
- **Contradiction resolution deletion not propagating** — resolving a contradiction by keeping the new memory deleted the old one locally but never notified paired devices; deletion now propagates immediately via ZynkSync
- **Real-time deletion missing tombstone timestamp** — delete-by-hash requests sent to peers were missing `deleted_at`, so the recreation guard on the receiving side could never fire; timestamp now included in all real-time deletion payloads
- **Ensemble local models grayed out on desktop** — production build check incorrectly disabled local GGUF models on all production builds, not just Android; desktop release builds now correctly allow local model selection
- **Memory decision API calls rejected by newer models** — `temperature` parameter sent to all providers was deprecated in newer models (claude-sonnet-5, gpt-5.5, grok-4.5), causing silent 400 errors and fallback failures; removed from all four provider helpers

### Internal
- Android CI: fixed NDK toolchain not on PATH during OpenSSL cross-compilation
- Android CI: fixed `sdkmanager` not found (setup-android action added before NDK install step)

---

## [0.9.2] — 2026-07-25 — Android Phase 1

### Highlights
- Android beta — full-featured app (API models + local ML stack) for Android phones and tablets
- Cross-device sync now works between Android and desktop over encrypted LAN
- Production release signing wired in; APK available on the GitHub release page

### Android
- App identifier set to `ai.containai.zynkbot` (matches Play Console draft)
- Full local ML stack runs on Android via Candle (embeddings, NER, safety classifier)
- ZynkSync, ZynkLink file sharing, and ZChat all functional on Android
- `MANAGE_EXTERNAL_STORAGE` requested at launch on Android 11+ for ZynkbotShare folder visibility
- `WRITE_EXTERNAL_STORAGE` requested on Android ≤ 9 (API 28)
- Foreground service starts correctly on Android 8 (API 26) with version-conditional notification channel
- `ZynkbotShare` folder created at `Downloads/ZynkbotShare/` on first launch

### Bug Fixes
- Fixed ZynkLink pairing showing "Remote Device XXXXXXXX" — acceptor now sends its device name during handshake
- Fixed tablet startup crash caused by permission request flow in `onCreate`
- Fixed Open in Files app crashing on Android 8 (external storage URI format invalid below API 29)
- Fixed `getShareDir()` and `openShareFolder()` crashing the app when called before storage permission granted

### UI
- Per-device expel button (×) in ZynkSync Synced Devices list — removes a device and notifies peers
- ZynkSync pairing code display no longer wraps mid-code on narrow screens

### Internal
- Release APK signed with production RSA-4096 keystore; signing config loaded from `keystore.properties` (gitignored)
- Repo-wide `.gitignore` patterns for `*.jks`, `*.keystore`, `keystore.properties`

---

## [0.9.0] — 2026-07-13 — First Public Release

First public release of Zynkbot as an open source project.

### Highlights
- Local-first AI assistant with persistent semantic memory
- Pure Rust/Tauri desktop app — no Python runtime required
- Supports local GGUF models, OpenAI, Anthropic, and xAI APIs
- Cross-device memory sync (ZynkSync) and peer-to-peer file sharing (ZynkLink)
- Device-to-device messaging (ZChat) with no cloud relay
- Conversation history with search and session resume
- Knowledge Base with RAG — index your own documents for semantic search
- Containment modes: Guardian, Child, HIPAA, Sovereign, Witness
- Multi-model Ensemble Mode with consensus detection
- Runs entirely on your machine — no telemetry, no phone-home

### Features
- Web search result links open in the system browser
- Image attachment support: JPG, PNG, GIF, WebP, BMP — routed to the vision API of the active cloud model
- ZynkSync pause/resume broadcasts to all paired devices instantly
- First-run setup wizard automatically downloads all required AI models
- Contradiction modal resolution propagates memory deletions to sync peers
- Session ID visible alongside User ID and Device ID in identity panel

### Security
- LAN traffic encrypted with TLS 1.3 (self-signed certificates, automatically trusted on pairing)
- Sync endpoints reject requests from unsynced devices
- Unsync propagates automatically to the peer device
- Pairing code rate limiting: 5 attempts per 5-minute window per IP

### Bug Fixes
- Fixed contradiction modal keep new/keep old buttons being swapped
- Fixed `original_text` not preserved when memory stored via contradiction resolution (KI-012)
- Fixed `original_text` not included in ZynkSync payloads (KI-013)
- Fixed contradiction modal crash on first memory conflict detection
- Fixed Anthropic streaming token counter always showing 0
- Fixed child mode system prompt not injected into OpenAI API calls
- Fixed sync never transferring memories when auto-sync was disabled
- Restored `Remember:` command for forcing memory storage
- Fixed `remove_api_key` not finding the `.env` file
- System memories no longer appear in user hybrid search results (KI-003)

### Internal
- `lib.rs` broken into 9 domain command modules for maintainability
- Verbose debug output gated behind `#[cfg(debug_assertions)]`
- CPU-only mode forced for embeddings and safety classifier

See [docs/FEATURES.md](docs/FEATURES.md) for the full feature list.

---

## Contributing to this changelog

If you're submitting a pull request, add a line to `[Unreleased]` describing what changed.
When a version ships, unreleased entries move under a new version heading with a date.
### Memory
- **Beliefs, opinions and values are remembered (Matt, 2026-11-29).** A philosophical conversation with a cloud model stored nothing: the memory rule of 2026-10-24 listed life, people, pets, work, home, health, feelings, plans, possessions, likes and dislikes, and a view the user holds was read as general knowledge. The yes rule and the fact-listing call now include "the beliefs, opinions and values they state as their own", not an idea only being weighed in a question.

