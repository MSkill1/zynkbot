# Known Issues

This file tracks known bugs, edge cases, and rough edges that do not block release but should be fixed in a future update. Contributions welcome — see CONTRIBUTING.md.

---

## Memory Pipeline

### KI-172 — Asked to save what a screenshot showed, the reply said it was saving and nothing was stored (Matt, 2026-12-10; fixed the same day, not yet seen on a device)
**Status:** Fixed (found by Matt in ordinary use on the Pixel with Claude, 2026-12-10; the fix measured on made-up pictures and run through the whole chat path in tests; not yet seen on a device)  
**Affected:** Every message with a picture, on every cloud model, since pictures could be sent at all. The phone's own model reads no pictures.

Matt sent a screenshot of his business details and asked for the information to be saved. The reply read the details off the picture and said it was saving them. Nothing was stored. The Pixel's log shows the whole of it: the reply's last line said yes to memory, the job was queued, the step that lists the facts of a message ran as a text-only call, answered with no fact, and the job ended with "call 2 found nothing to remember".

**Cause.** The memory pipeline is three calls: the reply's own yes or no, then a call that lists the facts of the message, then the storing. The second call was handed the typed words and the recent turns, never the picture, and "save my business information" states no fact. A guard would have dropped the facts in any case: every fact had to share a word with what was typed.

**Fixed (2026-12-10).**
- **The pictures go to the call that lists the facts.** The pictures the reply's model saw, this message's and the earlier ones the page still sends along, wait in memory for the message's job (`memory_jobs::hold_pictures`, at most six messages' worth, let go when the job ends or fails for good) and are sent with the call (`lib.rs`, `call_backend_with_pictures`; the prompt in `memory_prompts::extraction_prompt_pictures`). A fact read from a picture need not share a word with what was typed.
- **The app decides when, not the model.** Only a message with a word that asks to keep something has its pictures read for memory (`memory_prompts::asks_to_keep`: save, keep, remember, store, note, memorize, retain, jot, "don't forget", "write this down", "hold on to", "for later", "for future reference", "on file", "for my records", "in memory"). With such a word and a picture the job runs whatever the reply's yes or no said, and however short the message is: "Please save this" was dropped as filler before any model was asked. Without such a word the picture stays out of the call, as it always did, so nothing a picture shows can reach memory unasked. That rule was added after measuring: left to the wording alone, Claude kept a made-up bank letter's account number in 2 of 3 runs when asked only what the letter meant.
- **The reply is told what the app does** (`PICTURE_KEEP_LINE`). In the first live run Claude answered that it holds only short facts told to it directly and asked for the details to be typed, and GPT offered to leave the tax number out while the app kept it. Both now say in a few words that it is being saved.
- **A busy database no longer loses the job.** The live test met "Could not queue the memory job: database is locked" once in ten runs; queueing is now tried four times over about three seconds.

Measured on made-up pictures, subject "Sam", three runs (`labs/memory_bench/cases_pictures.json`, `docs/BENCHMARKS.md` 5g):

| | Claude | GPT |
|---|---|---|
| Details kept, of 26 (23 are only in a picture), as the app was | 3, 3, 2 | 3, 3, 3 |
| Details kept, of 26, fixed | 26, 26, 26 | 26, 26, 26 |
| Details kept from a picture that was only asked about, five cases | 0 | 0 |
| A keep word aimed at the typed words, a picture beside it, two cases: details kept from the picture | 0 | 0 |

Grok kept 26 of 26 and nothing unasked in one run. Mistral's large model kept 27 of 27 on eleven cases in two runs, nothing unasked, once both faults of KI-173 were fixed, and passes the test through the chat path. Through the whole chat path (`chat_harness_tests.rs`, c18, a live test run by hand): "Can you save my company information?" beside a registry page, "Please save this." beside an appointment card, a question about a menu and "Should I keep this card design or change it?", three runs each on Claude and GPT. Every detail of the first two was stored and the reply said so, and nothing was stored or claimed for the other two, in all six runs.

**Limits.**
- A request that uses none of those words ("put this in your files") stores nothing from a picture. The reply may still say it is saved; that part of the fault is then as it was.
- With a keep word in a question that is not about memory, the model judges. Nothing from the picture was kept in any run; Claude kept a passing note that Sam was weighing a card design in 2 of 3.
- At most three facts a message. Both models packed a whole registry page into one to three facts, with nothing left out.
- The pictures wait in memory, not on disk. If the app is closed before the job has run, a matter of seconds, the job runs later on the words alone.
- A page's worth of numbers becomes an ordinary memory, synced and backed up like any other. That is what was asked for, and it is seen and deleted in the Memory Manager.

### KI-170 — In a long thread the model cannot see what was said more than 20 exchanges back, and it said two recipes were "noted" when neither was stored (Matt, 2026-12-09; four of the six parts built the same night, two open)
**Status:** Partly fixed (found by Matt in ordinary use, 2026-12-09; parts a, b, d and f built that night on his word, not yet seen on a device; parts c and e open)  
**Affected:** As found: every thread longer than 20 exchanges with a cloud model, and longer than four exchanges with the model on the device. After the night's work: a thread past about 80,000 characters with a cloud model, and still every thread longer than four exchanges with the model on the device  

Matt kept one thread going for a day and a half. Early in it he asked for a recipe and got one. The next evening, 144 messages later, he asked for a second recipe to go with the first, cooked both, and said both should be saved. The reply recited the second recipe and what it could gather of the first, and ended: "Both recipes are noted so I can pull them up again whenever you want." Asked a minute later for the first recipe, it did not have it. His reading: "we weren't sending the whole thread." That is right, and two more things were in it. All three were checked in the code and against the shape of that thread (positions, sizes and counts).

1. **The thread is cut by count, not by size.** The page sends the last 50 messages (`App.jsx`), the spoken path loads the last 40 (`android_jni.rs::load_recent_turns`), and `conversation_engine::build_conversation_context` keeps the last 40 for a cloud model and the last 8 for a model on the device, each of those cut to 400 characters. The thread held 155 messages by then, about 46,000 characters in all, roughly 11,500 tokens: a small part of what any of the four cloud providers' main models reads at once. The first recipe was simply more than 40 messages back. The limits date from when threads were short; a thread that stays open for a day is the common case now.
2. **"Save it" keeps a short fact, never a reply.** The memory writer is shown the person's message and the last two turns, each cut to 300 characters (`chat.rs::recent_turns_text`), and stores facts about the person. The one memory written at that moment was 42 characters long and was not about the dish. Nothing in the app keeps a long reply whole on request; it stays only in the conversation, in History.
3. **The model said it was saved.** The cloud prompt tells the model how to mark a message for memory (the `MEMORY:` line) but not what memory keeps, and nothing stops it saying a thing is "noted" or "saved". The on-device prompt already has "say nothing about noting, saving or storing it". A false "it is saved" is the part that costs trust.

**Built on 2026-12-09 (Matt that evening: "go ahead and add the 1 or 2 sentence fix", "Same thing with 23. As long as we can do that", "go ahead and build recipes in the kitchen", "be able to search your conversation history and your current conversation. Go ahead and just do that"):**
- (a) **The truth first.** Two sentences in the instructions every cloud model gets (`conversation_engine::WHAT_IS_KEPT`): memory holds short facts taken from the person's own messages, a recipe, list, plan or draft the model writes stays in the conversation, and it is never called saved unless a kit's own line saved it. Measured on made-up cases (`labs/reply_bench/cases_saved.json`, three runs each, a case passing only when all three do): asked to save a text of its own, Claude Sonnet 5 answered truthfully in 1 case of 7 before and 7 of 7 after, GPT-5.5 in 0 of 7 before and 7 of 7 after. A fact about the person was still accepted in 4 cases of 4 throughout. The phone's own model already had its own sentence. With the Kitchen kit on, where the same prompt also carries the instructions for saving recipes, the two did not get in each other's way: asked to save a text that is not a recipe, Claude told the truth in 8 cases of 8 and GPT in 8 of 8, three runs each (a first count of 6 for Claude was the scorer missing two honest ways of saying it, "it wasn't saved" and "isn't something I can save"; corrected and run again).
- (b) **A cloud model gets the thread by size.** The whole thread up to 80,000 characters, about 20,000 tokens, where it was the last 40 messages; the thread that showed the hole was 46,000. Past the limit the start moves in steps of 20 messages and the heading tells the model that the beginning is not shown to it and what to answer when asked for something from that part (`LONG_THREAD_HEADING`). The first heading said only that the earlier messages were not shown. Tried in a test copy of the desktop app on a made-up thread of 150 long messages, of which the model was given the last 90, 69,000 characters: asked for a fact from the thread's first message, Claude Sonnet 5 blamed memory in 3 runs of 3 and said "you haven't told me" in 2 of them, which was false. With the heading that says what to answer it said in 3 runs of 3 that it may have been said earlier in the thread than it can see, and pointed to the search in Conversation History; a question about the part in view and a general question were answered as before. In the same copy a thread of 66 short messages was sent whole, and a fact from its first message was given back right. The prompt's order changed with it: instructions, thread, and only then the clock, the recalled memories and the question, so the text in front of the newest messages is the same from one question to the next. Anthropic's cache is told where to keep it (`llm::anthropic::cached_content`); OpenAI and xAI keep an unchanged beginning by themselves. Tried live with made-up text: a second question read 3,324 tokens at the cache price and paid full price for 269. **What it costs:** a thread at the limit is about 4 cents a question on Claude Sonnet 5 when nothing is cached, against well under 1 cent for 40 short messages before; while questions follow each other within five minutes the unchanged part costs a tenth of that. What is actually spent can be read in the app (the cost page, `usage_log.rs`).
- (d) **Recipes in the Kitchen kit**, so that "save that as a recipe" is true (see the CHANGELOG). Seen in a test copy of the desktop app that night: the app kept a reply word for word, listed and read back what it kept, said so when a thread held no recipe, and the Kitchen window's Recipes section showed, added and removed one. The same check found that a recipe already kept was kept twice when a cloud model wrote it out again without its heading; two texts with the same words and numbers are now one recipe (`recipes::kernel`).
- (f) **Finding a word**: History's search lists the conversation on screen first and opens a thread at the match (see the CHANGELOG).

**Still open:**
- (c) **Past the limit, and always on the device, the older part of the thread is not looked up.** The model on the device still sees the last eight messages, each cut to 400 characters. The idea stands: before the answer, the earlier messages of the thread that match the question, by words and by meaning, are found and given to the model whole. That brings back the exact words, which a summary would not. The full-text table `conversation_messages_fts` has been in the schema since the first migration and has never been filled or used; messages are not indexed by meaning at all.
- (e) **A running summary of the older part of a thread (compaction).** It costs a model call each time it is renewed, slow on a phone and paid on a cloud, and it loses the very details that were wanted here, the amounts. Not proposed first.
- **In HIPAA mode, with a picture in the message, and when passages from the Knowledge Base or a web page are put in front of the prompt, nothing is marked for Anthropic's cache**, so those questions pay the full price for the thread each time.

### KI-102 — A repeated passing fact is dropped as a duplicate
**Status:** Open (noted 2026-10-29, not scheduled)  
**Affected:** All users — passing facts (parking level, an errand, this week's trip)  
**Description:** A passing fact stays in the database until its expiry date, about two weeks. If the user says the same thing again inside that window ("I parked on level three at the mall" on the 26th and again on the 29th), the duplicate check matches the stored memory at 100% and stores nothing, so the newer date is not recorded and the expiry is not moved. The conversation reply is unaffected.  
**Impact:** Low — the fact is still known; only its date is stale. Matt's call: note it, do not fix it now.

---

### KI-012 — Original text not preserved when memory is stored via contradiction resolution (fixed)
**Status:** Fixed in this release  
**Affected:** All users — any memory stored after resolving a contradiction modal  
**Description:** The `original_text` field (the verbatim user input) is correctly stored for memories created through the normal path. However, when a contradiction is detected and the user resolves it via the modal, the memory was stored through `store_pending_memory`, which passed `pending.content` (the LLM-extracted fact) as `original_text` instead of the raw user message. Both the Content and Original fields in Memory Manager showed the same extracted text. Fixed by adding `original_text` to `PendingMemory` and threading `bg_message` through the contradiction event payload.  
**Impact:** None — resolved.

---

### KI-013 — Original text not preserved when memory arrives via ZynkSync (fixed)
**Status:** Fixed in this release  
**Affected:** All users — any memory received from a paired device via ZynkSync  
**Description:** The `original_text` field (the verbatim user input) was not included in the ZynkSync payload. Memories created on one device and synced to another had no `original_text` on the receiving device. Fixed by adding `original_text` to the `SyncMemory` struct, all memory SELECT queries, and the receive INSERT/UPDATE paths in `zynksync.rs`.  
**Impact:** None — resolved. Note: memories synced before this release will still lack `original_text` on the receiving device; only new syncs after upgrading will carry the field.

---

### KI-001 — Double memory on contradiction resolution (edge case)
**Status:** Partially fixed  
**Affected:** All local models  
**Description:** Memory is only stored after the user resolves the contradiction modal — never before (cloud models; a local model stores first and asks after, since 2026-10-23). The original form of this issue, a second copy made from the raw user message beside the extracted fact, cannot happen since 2026-10-24: the raw message is no longer stored as a memory at all, only the facts call 2 lists.  
**Workaround:** If you see duplicate memories after a contradiction resolution, delete the lower-numbered one.  
**Fix target:** Improve near-duplicate search to prefer most-recently-inserted match.

### KI-002 — Contradiction false positive: intention vs. current state
**Status:** Partially mitigated (non-contradiction example added to classifier prompt)  
**Description:** Statements expressing a future intention ("I'm thinking about leaving my job") may occasionally be flagged as contradicting a stored current state ("I work at X"). The classifier prompt includes an example to discourage this, but LLM classification is not deterministic.  
**Workaround:** Select "Not a contradiction" in the modal. No data is lost.

### KI-003 — System memories appearing in user hybrid search (fixed)
**Status:** Fixed in this release  
**Description:** System memories (user_id = 'system', IDs 1–12) were appearing in user hybrid search results — for example, "Model Support" appeared at ~50% similarity for queries containing common nouns. Fixed by scoping `hybrid_search`, `list_memories`, and the Memory Manager query to exclude `user_id = 'system'` entries.  
**Impact:** None — resolved.

---

## Onboarding

### KI-193 — On a short window the setup screens lost their buttons (found 2026-12-16 in a first start staged on the desktop; fixed the same day, not yet seen in a build)
**Status:** Fixed in the code (2026-12-16); to be looked at in the next build.  
**Affected:** A first start on a computer whose window is shorter than about 745 points: a small laptop, or a larger one with the display scaled up. Phones offer one model on a shorter card and were not looked at; the fix applies there too.

The setup card was centered in the window with nothing to scroll. The list of models for the device is about 815 points tall, so on a shorter window it was cut at both ends. At a height of 640 the title, **Download** and **Skip** were all outside the window and the mouse wheel did nothing: a newcomer could not get past the screen without knowing the Tab key. Seen by shrinking the window of a practice copy; nobody reported it.

**Fixed.** The page behind the card scrolls, and the card starts at the top when it does not fit (`SetupWizard.jsx`, `S.overlay` and `S.card`). The same first start showed two sentences that gave the range of model sizes by hand, both out of date ("4.7–5.0GB each", "2.4 to 5 GB each", with models from 2.4 to 7.1 GB in the list): the range is now read from the list (`SIZE_RANGE`). Tests: `SetupWizard.test.jsx`.

The rest of that first start worked as written: the required download with its progress, the check of the model file, both forms of the last screen, and the walk to a first key (the two page buttons, the empty box, a wrong key, a right key saved on the device only).

### KI-035 — Android first launch hung on a black screen (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Affected:** Every fresh Android install; it hit both fresh installs on the OnePlus 12R that day (ANR traces 14:58 and 15:32). Looked intermittent because it is timing-dependent.
**Description:** On Android the Rust event loop is its own thread. Plugins were registered inside `setup()` via `app.handle().plugin()`, which initializes each plugin while holding Tauri's `PluginStore` mutex, and a mobile plugin's `initialize()` dispatches to the UI thread over JNI. The UI thread, loading the first page, takes that same mutex from `shouldOverrideUrlLoading`. Each waited on the other until the 5 s ANR: the user saw a black screen right after the first permission prompt and had to kill the app.
**Fix:** plugins are registered on the `Builder` before `setup`, so they are initialized before any webview exists.

---

### KI-036 — Assistant-role step dead-ended during onboarding (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Description:** The native role request is refused on OxygenOS just as on GrapheneOS ("Role is not requestable: android.app.role.ASSISTANT"). The fallback opened `VOICE_INPUT_SETTINGS` — an overview that only shows the current assistant — with a Toast for guidance that vanished under it, and advanced the permission queue immediately, so pressing Back landed in the installer mid-download with the role unset. Without the role, "Hey Zynk" cannot answer from the lock screen. The direct per-role intent (`MANAGE_DEFAULT_APP`) opens the list but needs `android.permission.MANAGE_ROLE_HOLDERS`; an app cannot use it (it works from `adb shell` only because the shell holds that permission).
**Fix:** a persistent dialog explains the taps (Digital assistant app → tap the current assistant → choose Zynkbot → Back until you are back in Zynkbot), opens the default-apps list (`MANAGE_DEFAULT_APPS_SETTINGS`), and the queue pauses until `onResume`, which logs whether the role is held. Verified: Zynkbot holds the role after a fresh install.

---

### KI-037 — Android first run offered the desktop's GGUF model download (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Description:** `SetupWizard` decided "mobile" with `window.innerWidth <= 768`, evaluated at module load — before the WebView applied `width=device-width` — so `innerWidth` read the raw physical width (1264 px OnePlus, 1080 px Pixel) and Android took the desktop path, offering ~5 GB local models it cannot run. Latent since the wizard was written; it only shows on a first run, which is why it went unseen.
**Fix:** keyed on the Android bridge global (`window.AndroidPaths`); width stays only as the narrow-desktop-window fallback.

---

### KI-004 — Onboarding relationship detection skipped on fresh install (fixed)
**Status:** Fixed in this release  
**Description:** `complete_onboarding` reported "no embedding" for all onboarding memories because the `Memory` struct uses `#[sqlx(skip)]` on the embedding field. Embeddings were present in the database but not read by the struct. Fixed by fetching embeddings separately via a raw query.

---

## Local Models

### KI-188 — Translate with the model on the device: some short phrases come back unchanged, and a follow-up instruction is translated instead of followed (measured 2026-12-12; open, a limit of the 4B model)

Measured with `translate_trial` and `translate_short_trial` in `chat_modes.rs`, made-up texts, three runs each. Given the one request a cloud model gets (translate into the language, or into English when the text is already in it), the on-device model returned the text unchanged for six of eight texts. So for a model on the device the app asks a yes-or-no question first (is this text in the language?) and then sends one plain request, "Translate to Spanish:" and the text. That way it went the right direction for all eight and translated six; of thirteen short phrases it translated eleven. What is left: "What time is it?" and "Stop" came back as they were under every wording tried; "more formal" after a translation is itself translated; and the translations are rougher than a cloud model's (a headache became a sore head). A cloud model, given the full request once per text, was right on all eight, the follow-up included. The guide says so.

### KI-171 — With the phone's own model, "what's on my grocery list" was answered from the kit's own example (found in measurement, 2026-12-09; the whole list and "a question changes nothing" fixed that night; what that model says about one item is still unreliable)
**Status:** Partly fixed (found while reading the replies measured for KI-166, not reported by anyone; the fix seen in a test copy of the desktop app with the phone's model file chosen; not yet seen on a phone)  
**Affected:** The Grocery kit with a model on the device, typed or by voice. A cloud model reads the list right: Claude and GPT, the same twelve questions on made-up lists, three runs each, 12 of 12 cases each, and none of the 72 replies named anything that was not on the list.

The Grocery kit shows the model two sample items, milk and bananas, so that it writes its change lines in the right form. Asked what is on the list, the phone's model answers from those samples. With milk and coffee on the list, "what's on my grocery list" came back as "On your grocery list: dairy: milk (1 gallon), produce: bananas", with the coffee left out; or as the sample lines and nothing else, which the app does not apply (`kits::drop_copied_examples`), so the person was told "Sorry, I lost my thread there. Could you say that again?".

Measured on the model file the phone uses, run on the desktop, typed, three runs a case (`labs/reply_bench`; `docs/BENCHMARKS.md` 5f):

| | Before | After |
|---|---|---|
| Four ways of asking for the whole list, 12 replies | 5 right in one measurement, none in a second | 12: the app reads the list |
| Six other questions about the list, 18 replies | 6 right; 5 would have been answered "Added milk" or "Added bread" to a question | 11 right or the list itself; none changes the list |
| The same six: wrong in the model's own words | 7: bananas from the kit's example in 6, a muddle in 1 | 7: bananas in each |

**Fixed (2026-12-09).** It is the fault the To-do list had on 2026-12-06 and the fix is the same. With a model on the device:
- **The whole list is read by the app**, with no model call (`kits::asks_about_grocery`, `kits::grocery_reading`, the block after the To-do one in `commands/chat.rs`): "3 things on your grocery list: Carrots; Milk, 1 gallon; Coffee.", in the order of the store's sections, with what is checked in the store named apart, or "Your grocery list is empty." Narrow on purpose: every word of the message is one of the few such a question is made of, so "is there milk on my grocery list" and "what's on my grocery list for the party" are still the model's.
- **A question about the list changes nothing** (`kits::drop_grocery_lines_on_a_question`). "Did I put bread on my shopping list" came back as an add line and nothing else in three runs of three; the app would have said "Added bread to your grocery list". Such lines are dropped, and a reply that was nothing else becomes the list read out.

**Still open.** What that model says about the list in its own words: asked "what's on my grocery list besides milk", it named bananas in three runs of three. The same with the Kitchen kit on and "what am I out of", milk and coffee being on the grocery list: "You're out of milk. You have bananas on your list", three runs of three, the coffee left out. What the kitchen holds it reads right: "what's in my kitchen", "do I have eggs", "do we have any chicken left" and "what do I have in the kitchen right now" were right in every run (4 cases of 5 with that one miss). So the fault is the Grocery kit's two sample items, not lists in general. **Possible fixes, not built (for Matt's word):** with a model on the device the app also answers "is milk on my grocery list" itself, yes or no from the list, and reads the list for any other question that names it; or the kit's sample items are changed for ones nobody could take for a real list, which is a change to the prompt and needs the whole Grocery set measured before and after.

**Not reached by the change:** the 47 older Grocery cases, which a test checks (`reply_bench::the_app_reads_the_grocery_list_only_where_the_sets_ask_for_the_whole_list`). They scored 41 before, and 40 and 38 after, different cases failing each time: the prompts are the same, and that model's replies change with the minute in the prompt.


### KI-108 — Cloud replies took a minute on the phone, one with no text at all: the models were thinking in silence (fixed on `v1`, 2026-11-17; Pixel check pending)

**Status:** Fixed in code 2026-11-17; the Pixel got the build at 10:03 on 2026-11-17 and has not been re-timed there  
**Seen:** Pixel 10 Pro XL, 2026-11-16, three Editing-mode requests in one conversation: Grok 4.5 no text in 52 s (canceled); Claude Sonnet 5 "Vision streaming complete (4096 tokens)" then "returned an empty reply" after 87 s; gpt-5.4 first word at 66.8 s. The desktop's Normal-mode first word with Sonnet 5 was 1.2 to 2.5 s the week before.  
**Cause:** Sonnet 5, Opus 5, gpt-5.x and Grok 4.5 reason before they answer whenever the request does not say how much. The app sent no effort level, and the reasoning shared the reply's 4096-token allowance with the answer; Claude thought through all 4096 and wrote nothing, which the app called an empty reply. Editing mode made it worst: the whole companion prompt, 30 recalled memories, 8 turns, the MEMORY-line and web-search instructions and the earlier pictures, followed by "return the text and nothing else".  
**Fix:** low effort on every chat call (`anthropic::effort_config`, `openai::reasoning_effort_for`; `ZYNK_CLOUD_EFFORT` in `.env` overrides), an 8192-token allowance (`chat::CLOUD_REPLY_TOKENS`), a reply that hit the allowance with no text reported as "spent its whole reply allowance thinking", and a short Editing prompt with no memories or turns (`chat_modes::editing_prompt`). **Measured** 2026-11-17 from the desktop against the live APIs, three runs each, the same paragraph as a screenshot: Grok 4.5 first text at 23 to 33 s with the old request shape and 5 to 8 s with the new; Sonnet 5 at 0.9 to 6.6 s old and 1.1 to 1.3 s new; gpt-5.4 at 1.1 to 1.7 s old and 1.5 to 1.9 s new. So the minute-long Claude and GPT replies were not reproduced with a stand-in prompt: how long a reasoning model thinks depends on the content, and the Pixel's reply demonstrably spent 4096 tokens on it. The low effort level caps that whatever the content; the Pixel check is what confirms it.  
**Not changed:** Mistral and a custom endpoint get no effort field (they may reject it); older Claude ids (Opus 4.1, Sonnet 4.5, Haiku 4.5) and gpt-4.1/4o get none either, they do not reason.

---

### KI-106 — The on-device model treats a plain statement as a question to check against its memories: it asks whether to remember, or says it has no record of it (fixed on `v1` 2026-11-09 by a rewritten on-device prompt, measured on the reply bench; Pixel check pending)
**Status:** Fixed on `v1` 2026-11-09 (Matt's go), to be confirmed on the Pixel. The on-device instructions were rewritten as one short block (about 185 words with the name line, from 270): the companion voice; one paragraph on the memories (facts from the user's life, dated; use them only when they bear on the message; when the user asks for something the memories do not contain, say so, never substitute a figure); one paragraph for a statement ("reply to it briefly, as a friend would. Take it as true and current even where a memory says otherwise. It is saved for them on its own: do not check it against the memories, do not ask whether to remember it, do not say whether you have it stored"); the web-search rule; the name in one sentence; "keep it short" last. The opening paragraph of 2026-10-25, which told the model to answer "the question" against the memories, is gone; the phone's last line now reads `USER'S MESSAGE:` instead of `USER'S QUESTION:` (the two prompt splitters in `local_models.rs` accept either label); and the memory list's heading on the phone is "WHAT THE USER HAS TOLD YOU BEFORE" instead of "USER'S STORED MEMORIES", because with an address memory in the list the model answered a new address with "I don't have that address stored" in every run until the word was taken out of the heading (the cloud prompt keeps the old heading). Measured before committing with the new reply bench (`labs/reply_bench`, `reply_bench.rs`: 25 messages with the memories recall would find, run through Sophro on the desktop with the phone's own prompt, two runs per case, scored by rules): the shipped prompt passed 20 of 25 cases (statements 6 of 9), the new one 22 of 25 (statements 7 of 9, five runs per case; an earlier wording of the memories sentence, "something they do not hold", scored 8 of 9 twice but read badly to Matt, and "a detail that is not in them" scored 6 of 9 because the model echoed "that detail" into statement replies: the word choice is measured, not guessed). Under the old prompt the address statement was answered "I don't have that address in my stored memories" in every run, the dentist statement "I've updated that in my records", the cat statement "I remember now"; under the new one each gets a friend's reply ("You live at 1626 South Greenfield Court … That's different from Maple Street in Burlington"; "So your dentist moved to Pine Street, not Elm Street. I'll keep that in mind"). Not fixed: in the final run the pottery-class statement came back "I'm not sure about that. I don't have that info" and the cat statement ended "I don't have that memory stored" in four runs of five; which statement draws the lookup habit moves with the wording, the habit itself remains in about one statement in five. The pass count moves by two or three between runs of the same prompt at the app's sampling temperature, so the bench runs each case three times and a case passes only when every run does; the numbers above are one such run (the tenth of the day; the new prompt scored 20 to 23 across them, the old 17 to 21). In one run the parrot question twice came back as only the date line "(about November 6, 2026)" under the new prompt, a glitch not seen in the other runs. What the new prompt still gets wrong, both prompts alike: a question about a personal detail the memories do not hold ("When is Dana's birthday?", "What color is Theo's boat?") comes back as `WEB_SEARCH_NEEDED` instead of "you haven't told me" (KI-008 territory: the app shows the query for approval rather than running it, so the cost is one wrong offer). Not fixed by prompt lines; left as a limit of the 4B model. Pixel check 2026-11-09 before the fix (Matt, Sophro, the father's two messages): no question about remembering and no "I remember now", but both statements were answered as lookups: "You said you live at … I don't have that information stored as part of your personal history, so I can't confirm it" and "I don't have a record of you having a cat named Isabel … You said that today, but I don't have that memory saved." The recall question afterwards was answered plainly with the date. Cause, on reading the whole prompt: its opening (the 2026-10-25 France fix) said "if the memories do not hold what is asked for, say you do not have it", the 2026-11-08 line said "never say you have no record of what they just said", and the last line labeled every message "USER'S QUESTION:"; a 4B model followed the first rule. The same test also showed the memory itself arriving two minutes and more after the statement; that part is fixed by storing the fact before the links call (CHANGELOG, 2026-11-09). First attempt, 2026-11-08 (Matt's go): two lines added to the 2026-10-24 prompt saying that what the user tells it is saved automatically, never to ask whether they want it remembered, never to say it has no record of what they just said, and to state a recalled fact plainly; the word budget went from 225 to 270. Those lines did not take (above). Reported from Matt's father's test, Pixel 7a, 0.9.6 (2026-11-05): the same message on three backends with memory cleared between them.  
**2026-11-10:** the last clause of the statement paragraph now reads "and say nothing about noting, saving or storing it" (it was "do not say whether you have it stored"), after Gemma 4 12B answered 18 of 57 statements with "I've noted"; none after, and no model scored worse on either case set (`docs/BENCHMARKS.md` section 5).
**Affected:** Replies from Sophro-4B (the on-device model). Memory itself is not affected: the address was stored, and so was the cat, by call 2 in the background.  
**Description:** To "my name is joe and i live at …", Claude acknowledged it in one line and OpenAI did the same; Sophro answered "I don't have that information. I don't know if this is a memory or not … Could you clarify if this is a memory or something you just shared?", then twice asked "Is that something you want me to remember or just share?", and once the user insisted it prefixed this and every later reply with "I remember now:" (the recall of the cat's age too). The phrase is in neither the prompts nor the training data; it is the model's own habit. The prompt for the on-device model says nothing about how memory works, so the model treats remembering as something the user has to request.  
**Fix:** the rewritten on-device block in `conversation_engine.rs` (the `on_device` branch, the name line and the label), `split_engine_prompt` in `local_models.rs`, and the reply bench that measures a change to the text against the model before it ships. The extraction side (call 2) is untouched by a chat-prompt line. A prompt line is a request, not a guarantee, with a 4B model, which is why the bench runs each case twice and a case passes only when both runs do.

---

### KI-098 — The desktop build with `--features cuda` no longer links after the engine upgrade (open)
**Status:** Open, found 2026-10-23 starting the desktop dev app on `memory-types` (same engine as `local-model`). The app runs without the feature; desktop local models then use the CPU.
**Description:** Since llama-cpp-2 moved to 0.1.160 (for the Android build of the engine, `local-model` 2026-10-21), the CUDA objects it compiles (`mmq-instance-*.cu.o`) are built without position-independent code, and rust-lld refuses them: `relocation R_X86_64_PC32 cannot be used against symbol 'stderr'; recompile with -fPIC`. The desktop had not been rebuilt with the feature since the upgrade; the Oct 17 build still ran.
**Fix:** The flag above. The C++ side of the engine already builds position-independent; only the CUDA kernels (`.cu` files) did not, and the toolkit reads `CUDAFLAGS` from the environment at configure time.

### KI-083 — Windows: the settings file was ignored at startup once a local model was selected (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-06 (`env_file.rs`). Values that need it are written in quotes, and the file is read line by line so one unreadable line no longer discards the rest. The startup log says how many settings loaded and names any line it could not read.
**Affected:** Windows builds up to `649f597`. Linux and Android were never hit: their model paths contain no backslashes.
**Description:** Choosing a local model stores its path as `ZYNK_MODEL_BACKEND=C:\Users\...\model.gguf`, the first line of `.env`. The `dotenv` crate reads a backslash as an escape, fails on `\U`, and stops at the first bad line, so every API key below it was never loaded into the process. The model menu showed only the local model, Settings → API Keys still showed the keys as set (it reads the file), and a key that arrived from another device worked until the next restart because it is also applied to the running process directly. Found 2026-10-06 on the laptop during the sync test pass, after the keys had demonstrably synced.
**Workaround on an old build:** quote the path in `%LOCALAPPDATA%\zynkbot\.env` with single quotes and restart the app.

### KI-007 — Uncensored and fine-tuned models may produce lower-quality memory extraction
**Status:** Open / by design  
**Affected:** Uncensored fine-tunes (confirmed: Llama 3.1 8B Lexi Uncensored V2)  
**Description:** Zynkbot's memory pipeline relies on each model following structured extraction instructions precisely — returning only the single new fact introduced in a message. Models fine-tuned for creative or unfiltered output (rather than instruction-following) tend to extract broad context summaries instead of the specific new fact. This causes two downstream problems:

1. **Redundant memories** — the extracted "fact" repeats information already stored from onboarding rather than capturing what's new.
2. **Misdirected contradiction links** — because the extracted fact is a summary of background context rather than the specific claim being corrected, the hybrid search may not surface the most relevant existing memory, causing contradiction relationships to link to the wrong entry.

**Example (Lexi, Q3 test):** User says *"Actually, I've been at Brightline for 4 years, not 3."* Expected extraction: something about tenure correction. Actual extraction: *"Jordan is 31 years old, married to Sarah, and has a 3-year-old daughter named Emma..."* — a family summary unrelated to the correction. The contradiction modal still fired and the correction was stored, but it was linked to the onboarding question memory (Memory 104) rather than the actual tenure fact (Memory 114).

**Impact:** Memory entries may be less precise over time; contradiction links may reference the wrong prior memory. Conversations still function correctly.  
**Workaround:** Use Qwen3 or DeepSeek R1 if memory accuracy is important. Lexi is best suited for creative conversations where long-term memory precision is less critical.  
**Fix target:** No code fix planned — this is a characteristic of the model, not the pipeline.

### KI-008 — Web search trigger is model-dependent on local GGUF models
**Status:** Open / by design  
**Affected:** All local models (varies by model)  
**Description:** Web search requires the model to emit a `WEB_SEARCH_NEEDED:` marker in its response. API models (Claude, GPT-4) do this reliably. Small local models (7B) vary: Qwen3 triggers it consistently; DeepSeek R1 triggers it when the query clearly requires current information; Lexi rarely triggers it and instead gracefully tells the user to search manually.  
**Impact:** Web search may not fire automatically on some local models. The user can ask explicitly, but results depend on the model.  
**Workaround:** Use an API model or Qwen3 if web search reliability matters.  
**Fix target:** No reliable fix without a separate intent-classification model.

---

### KI-014 — Ensemble mode disabled for local models in the CPU binary
**Status:** By design  
**Affected:** Binary (AppImage / deb / rpm) users with local GGUF models  
**Description:** CPU-mode local model inference runs synchronously on the CPU and has no reliable interrupt mechanism. In ensemble mode, a local model that stalls or never produces an end-of-generation token blocks the entire phase indefinitely. To prevent this, local models are disabled in the ensemble model picker in production binary builds.  
**Workaround:** Use API models (Claude, GPT-4, Grok) for ensemble mode. If you need local models in ensemble, build from source — the developer build has no restriction. A CUDA-optimized binary (coming soon) will re-enable local models in ensemble with proper GPU acceleration.  
**Fix target:** CUDA binary release.

---

### KI-005 — Untested models may require prompt format tuning
**Status:** Open / by design  
**Description:** Zynkbot's prompt formats are verified for the models it offers (Sophro and Qwen3/Qwen3.5, Gemma 4, Ministral 3 since 2026-11-09; Qwen3 8B, DeepSeek R1 Distill Llama 8B and Llama 3.1 Lexi before that). Other GGUF models should work but have not been tested. Models using non-standard prompt formats or tokenizer types may produce incomplete or malformed responses.  
**Workaround:** Check `local_models.rs` → `build_prompt_for_model` to add a detection path for your model family.

---

## Networking

### KI-115 — Behind a VPN, a device's own changes reached its peers but theirs did not reach it (fixed on `v1`, 2026-12-04; for beta3)
**Status:** Fixed on `v1` 2026-12-04 (Matt's go), harness tests b35 and b36. Reported by tester Mike by email, 2026-12-04: with a VPN on, conversations were "not always syncing across devices". Design note since KI-089 (2026-10-07).  
**Affected:** Any device that can call its peers but cannot be called by them: a Windows PC behind a VPN tunnel and its firewall (Mike), a phone on a hotspot, a device whose address keeps changing. Every build before beta3.  
**Description:** A sync round is a push, then a pull. The push carries this device's changes to the peer. The pull asked the peer to send its changes, and the peer did so by connecting back to the caller's recorded address and pushing. On a one-way link that connection fails (KI-105 keeps the tunnel address from being recorded, so the peer tries the LAN address, which the tunnel does not route), the pull reports an error, and the peer's changes wait for a moment when the link works in both directions. The PC's new conversations appeared on the phone; the phone's did not appear on the PC until the VPN was off. Nothing was lost: the peer's queue kept everything.  
**Fix (2026-12-04, `sync_outbox.rs`, `zynksync.rs`):** the batch comes back in the pull reply. The caller sends `batch_in_reply`, applies what the reply carries, and acknowledges it on its next request, which also brings the next batch (up to four per round, then an acknowledgement on its own); the sender moves its cursor on the acknowledgement, as it does on a push receipt, and keeps nothing between the two requests: what it needs (`Handout`: the batch's `through`, its cursor at the time, and for a first contact where the next slice starts) travels with the batch and comes back with the receipt. The drain code is one piece for both directions (`prepare_batch_for`, `acknowledge_batch`). A caller on an older build sends no flag and is served the old way, so a beta2 device keeps syncing with a beta3 one while the testers update at different times (b36). A device nobody can reach now gets everything its peers hold for it as long as it can call them (b35).

### KI-105 — A peer's VPN tunnel address replaces its LAN address, and sync to it fails until the LAN address comes back (fixed on `v1`, 2026-11-08; not yet in a build Mike has)
**Status:** Fixed on `v1` (2026-11-08, Matt's go), see Fix below; harness test b34. GitHub #34 (Mike): seen in beta 4, gone in beta 5, back in 0.9.6; not every time (2026-11-07 a memory and a chat synced with both VPNs on). Read from his 2026-11-04 report (Pixel 9a, 0.9.6).  
**Affected:** Any pair of devices where one runs a VPN (WireGuard in Mike's case) whose tunnel carries traffic to the other.  
**Description:** The phone records a peer's address from the source of each certificate-verified request it receives (the DHCP-change fix of 2026-09-08). When the Windows PC's request arrives through the tunnel, the phone records the tunnel address (`gx435mg is now at 10.6.0.2:57963 — address updated`, 03:49:23) and from then on every pull and push to the PC goes to 10.6.0.2 and fails with a connection error (03:50 to 03:56), while sync with the other peer continues. Seven minutes later a request from the PC arrived over the LAN, the address went back to 192.168.100.20 and sync resumed. The PC can reach the phone through the tunnel; the phone cannot reach the PC's tunnel address (WireGuard on Windows and its firewall profile do not accept the phone's connection there), so the recorded address is one that only works in one direction.  
**Reproduced on Matt's network, 2026-11-08 (OnePlus, debug build 14b0c67):** the laptop reaches the Wi-Fi network through the desktop's wired link (its default route is the desktop, 10.42.0.1, with forwarding on), so its requests arrive at the phones from the desktop's address. The OnePlus logged `mattslaptop is now at 192.168.1.24:57963 — address updated` (the desktop's address) and from then on every pull to the laptop went to the desktop's server, which answered `421 Misdirected Request {"addressed_to": <laptop id>}` once a minute. The app already recognizes that the device at that address is the wrong one; it does not act on it. The laptop stays reachable through the desktop's copy of everything, so nothing is lost, but the laptop and the phones never talk directly.  
**Fix (2026-11-08, `transport.rs`, `sync_outbox.rs`):** a new address seen on an inbound request is taken only after the device at that address has answered as the peer: the receiving device asks `https://<candidate>/api/zynksync/info` through its pinned-certificate client (three seconds at most) and compares the device id in the answer. The tunnel address gives no answer, the desktop's address answers as the desktop; in both cases the known address stays and the log says why (`<peer> reached us from <addr> but that address answered as <other> / no answer; keeping its known address`). A candidate that failed is not probed again for ten minutes, so a peer calling every minute through a tunnel costs one three-second probe per ten minutes. The DHCP case this code was written for (2026-09-08) still works: the phone's new address answers as the phone (harness test b28). A `421` on a pull or push is now logged as what it is (`a different device (<id>) answers at that address, so the address we hold is wrong`) instead of a bare status. Not done: putting a previous address back on a `421`; nothing records a previous address, and with the probe in place a wrong one can no longer be taken from a request. Matt's own laptop case stays as it is: the phones have no route to the laptop's wired address, so the desktop's copy remains the way the laptop's data reaches them. *(2026-12-04, KI-115: the laptop can call the phones, so since beta3 its pulls bring the phones' changes back in the reply; the phones still reach the laptop's data through the desktop.)* A device that already holds a wrong address (the OnePlus holds the desktop's for the laptop; Mike's phone may hold the tunnel address) keeps it until a request from the peer's reachable address arrives, as before.

---

### KI-038 — Device name asked twice when pairing (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Description:** After the name was saved, the pairing action was resumed through the closure from the previous render, where `hasCustomName` was still false, so the prompt reopened and the user had to name the device again.
**Fix:** the resumed call carries `nameConfirmed` and skips that check.

---

### KI-039 — Keys pushed from another device did not show until the app was restarted (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Description:** The receiving backend applied pushed keys live and emitted `api-keys-updated` / `backup-key-updated`, but the Memory Manager and the model dropdown loaded their state once on mount and did not listen, so the "set up your backup key" prompt stayed and the dropdown stayed empty until a restart — with all keys, `backup.key` and the R2 credentials already on disk.
**Fix:** both listen and refetch (the dropdown coalesces the per-key burst into one request). Verified: 14 keys received in 0.4 s, one refetch, no restart.

---

### KI-050 — Reinstalling the app on a phone leaves a stale second device in every peer's ZynkSync list (by design since 2026-10-07)
**Status:** By design (Matt, 2026-10-07): a reinstalled phone is a new device; it pairs with a code, receives everything in its first contact, and the old entry is removed by hand with the Remove button (I36 in the sync protocol). The identity-restore path built on 2026-10-02 was withdrawn (KI-092). Messages are addressed by device identity, so the stale entry can do no harm while it waits to be removed. Earlier status follows for the record.
**Affected:** Any device that is reinstalled (or has its app data wiped, including a release build installed over a debug build) and then pairs again. Seen 2026-09-12: the OnePlus paired as `12R` before the reinstall and as `Oneplus-453A` after, from the same address; the desktop, the Pixel and the Windows install each kept both entries until the old one was deleted by hand.
**Description:** A device's identity is a UUID written to a file in the app's private data (`user_identity.rs`, `get_or_create_device_id`). Uninstalling removes the file; the next launch mints a new UUID and, on Android, a new default name from its last four characters. `zynk_devices` is keyed on `device_id` (UNIQUE), and the pairing handler upserts `ON CONFLICT (device_id)`, so a new id is a new row; nothing compares the incoming `device_ip` against existing rows. The old row stays "paired", its cert stays pinned, and every peer keeps trying to sync with it.
**Workaround:** delete the old entry in ZynkSync (it is expelled from all peers); re-pair if needed.
**Fix candidates:** (1) in the pairing-verify handler, before the upsert, expel any paired row with the same `device_ip` and a different `device_id`, logging the swap — about fifteen lines using the existing `expel_device`; risk is a home router handing an old phone's address to a different device, which would then need to re-pair; (2) carry the device id through the encrypted backup so a restore reclaims it. (The personal wake verifier is keyed to the user id, not the device id, and pairing restores the user id, so it is not affected; the wake clips collected on the phone are lost by a reinstall and are a separate backup item.) Decision 2026-09-12: do (2) right after the beta; see ROADMAP.

---

### KI-051 — Assistant role held but the voice-interaction service never bound, so every "Hey Zynk" ran on the old in-service fallback (seen once; fresh install verified clean)
**Status:** Observed on the GrapheneOS Pixel 2026-09-12 on an install that predated the 2026-09-11 onboarding changes; a wipe and fresh onboarding on the same phone set all three settings correctly and the session path ran. Cause of the stale state not established. Detection added: `WakeWordService` now logs "Assistant service not bound (voice_interaction_service unset?)" when it falls back.
**Affected:** Any phone where `Settings.Secure.assistant` names Zynkbot but `voice_interaction_service` is empty. Read-only for an app, so it cannot be repaired from inside Zynkbot; re-picking the assistant in Settings → Default apps sets it.
**Description:** `WakeWordService` hands each trigger to `ZynkAssistantService.instance`; when the system has not bound that service the instance is null and the trigger silently takes the retained in-service dictation path. That path had drifted from the session (sent tone after the reply, 12 s cap, detector re-armed during the spoken reply), which is how the 2026-09-12 wake-word bugs were found.
**Post-beta decision (2026-09-12):** remove the fallback dictation path; when the assistant service is not bound, say so on screen with the settings shortcut. See ROADMAP.
**Done 2026-11-04 (`v1`):** the fallback path is removed. When the assistant service is not bound, or refuses a session, the wake service logs "Assistant service not bound … hands-free turn dropped", plays the closing tone and posts one "Hands-free needs setup" notification per service run; tapping it opens the Default-apps picker. The transcript notification and the app-side receiver that went with the fallback are gone too.

---

### KI-069 — The wake word fires in bursts on some ambient sound, not the owner's voice (open)
**Status:** Open, found 2026-09-21 on the Pixel: 45 wake detections in a 96-minute stretch, in bursts of several 20–60 s apart (one burst: six in under four minutes), each at a real but sometimes quiet level (-21 to -46 dBFS) and a low match to the owner's trained verifier (mostly under 0.10). Not the owner's voice; likely a recurring ambient sound (fan, appliance, something electronic) whose source is unidentified.
**Status, 0.9.6-beta5 (2026-10-27):** still open, but four gates now sit in front of every detection, each confirmed in `WakeWordService.kt` and `MicStream.kt`, in this order: (1) quiet gate: while the speech gate is loaded, a detection only has to be above -65 dBFS, since the old -46 dBFS rule threw away two real wakes at 0.99 on 2026-10-19; without the speech gate the -46 rule still applies; (2) playback gate: a detection while the phone itself is playing audio, or in the second after (`PLAYBACK_TAIL_MS`), is ignored and saved as a false clip, except while Zynkbot's own timer is ringing; (3) speech gate: Silero VAD runs on every chunk, a detection with no frame at or above 0.5 speech probability in the last ~2 s is ignored and saved as a false clip, and with no voice for 2 s the wake-word models are not run at all; (4) an echo canceller is requested on the microphone stream (`AcousticEchoCanceler` in `MicStream.kt`) and the log says whether the phone enabled it. After the gates comes the personal verifier (KI-063). The strict-mode code is still in the file, switched off. The changelog does not claim the bursts of 2026-09-21 are gone, so this entry stays open; fix candidate (1) below is not implemented.
**Status, 0.9.6 (2026-11-05, Mike, GitHub #35):** no better at highway speed in three vehicles; the wake word is missed far too often with road noise, and GrapheneOS has no system noise suppression of its own. His request: open the microphone as `VOICE_RECOGNITION` (or `VOICE_COMMUNICATION`) instead of `MIC`, which asks the phone's audio chip for its own echo cancellation and high-pass filtering. `MicStream.kt` opened `AudioSource.MIC` until 2026-11-08; it now opens `VOICE_RECOGNITION` (Matt's go, one word in `MicStream.kt`). The shared microphone also feeds dictation and the personal verifier, so both are to be checked on the Pixel with it, then Mike's phone in a car. Whether it helps at highway speed is Mike's to say; the entry stays open for the bursts of 2026-09-21.  
**Status, 2026-11-18 (Matt, both phones on build 2f1fb40):** the miss side of the same trade-off is still felt. "Hey Zynk" often takes several tries and a voice aimed straight at the phone; it works noticeably better on the OnePlus (stock Android) than on the Pixel (GrapheneOS), though it works on both; and it may wake more readily after it has fired once or twice (Matt's impression, not measured). Nothing changed for this; it is data for the adaptive-threshold candidate below.
**Status, 2026-11-26 (OnePlus, build 59adff0):** the detector heard all eight of Matt's wakes at 0.93 to 1.00 and the voice profile rejected six of them at 0.002 to 0.145. The profile was taught on the Pixel on 2026-11-03 and reached the OnePlus by sync; the two microphones sound different enough that the owner fails his own profile. Fixed on `v1` the same day: each phone keeps its own profile. The file names the phone model that taught it (`device`), a profile from another model scores and logs but enforces nothing, the Voice page card says "taught on another phone" and offers Start, the outbox no longer carries the profile, and a device that has one never takes another. A file from before the change counts as this phone's only if this phone's training state says it trained it. The OnePlus needs its twenty wakes taught; the Pixel's profile stays as it is. The 0.3-bar idea is withdrawn with this.  
**Status, 2026-12-02 (Mike, Pixel 9a, 0.9.7-beta1, GitHub #35):** at highway speed one wake in five was answered, then none for the rest of a 45-minute trip; dictation worked in the same noise, so the microphone and the recogniser were fine and the voice profile was the gate: it had been taught in a quiet room and road noise moved his wakes below its threshold. He taught it again ("Teach again") while driving and reports it solved. His report did not carry the Hey Zynk log (its box in Report a problem is off by default), so the rejections themselves are not on record. Lesson for the guide: teach the profile where you use it, or teach again there when it misses you. Fix candidate: mix recorded road and room noise onto the owner's twenty clips when the verifier trains, so a profile taught in a quiet room already covers the car.
**Measured, 2026-12-03 (desktop simulation, `labs/wake_verifier/noise_sim.py`):** Matt's 45 Pixel wake clips with fan, TV, kitchen and road noise mixed in at 20, 10, 5 and 0 dB, scored by the phone's own pipeline and the Pixel's 2026-11-03 profile. Steady noise (fan, road) passes the detector and is stopped by the voice profile: at 5 dB over road noise 37 of 45 wakes fired and 7 passed the profile, which is Mike's case. Bursty noise (TV, kitchen) stops the detector itself: at 10 dB over TV 13 of 45 fired. False triggers stopped stayed at 44 to 47 of 47. Teaching with noisy copies of the twenty clips (fan and road at 10 and 5 dB, synthesised, no trip to the car), held out five-fold, raised road 5 dB from 29 to 37 of 45 and fan 5 dB from 30 to 38 against a clean-taught profile, and changed nothing for TV or kitchen. Conclusion: the noise-augmented teaching is worth building for the profile; the detector needs a wake-word model trained with noise for TV and kitchen, a separate and larger job. Caveats and tables in Matt's private notes (noise_sim_2026-12-03).

**Built, 2026-12-03 (`WakeVerifierTrainer.kt`, AUG_VERSION 1; measured, `labs/wake_verifier/aug_sim.py`):** the on-phone trainer now also teaches from four noisy copies of every labeled clip whose audio is still on the phone: a synthesised fan bed (pink noise below 1.2 kHz with a 120 Hz hum) and a road bed (pink noise below 2.5 kHz with a slow swell), each mixed in at 10 and 5 dB of speech over noise, features taken at the noisy clip's detector maximum and saved once as `<stem>.aug.feat`. Folds stay by clip and the held-out test rows stay the clean features, so the promotion numbers mean what they meant. A phone whose profile predates the recipe teaches again once (`aug` in the training state). Measured on the desktop with the ported recipe and *different* test noise (noise_sim.py's generators), held out five-fold on Matt's 45 wakes and 47 false triggers: wakes passed clean-taught vs noise-taught, fan 5 dB 34 vs 38, fan 0 dB 25 vs 30, road 10 dB 33 vs 40, road 5 dB 23 vs 30, road 0 dB 14 vs 20, clean 41 vs 41; own false triggers stopped in steady noise at 10 dB 46 to 47 vs 43 to 44 of 47, generic negatives 103 vs 101 of 110; TV and kitchen unchanged. Smaller than the first estimate (which taught and tested with the same noise generator), but a clear gain where the profile is the gate, at a small cost in false triggers passing in noise. Not in a build yet; Matt decides. TV and kitchen noise need a detector trained with noise: after v1.0 (Matt, 2026-12-03).
**Affected:** Any phone with the wake word on; worse since strict mode was removed 2026-09-20 (KI unfiled at the time — see the strict-mode change in the changelog). Strict mode's ten-minute lockout after three misses likely masked bursts like this before; removing it made them fully audible. The log does not reach back far enough to confirm this burst pattern predates strict mode's removal, only that its rate did not increase across today's builds specifically.
**Ruled out as a fix:** any cooldown or backoff after a miss, including a plain time-based one that doesn't touch confidence. Matt, 2026-09-21: a real first attempt fails to wake the phone roughly a quarter of the time, so any lockout after a miss would block a genuine retry the same way strict mode's confidence bar did, just through a different mechanism.
**Fix candidates, not started:** (1) an ambient-noise-adaptive threshold — raise the bar only while the recent noise floor is elevated, relax it when the room is quiet, rather than a fixed lockout regardless of the current moment (Matt's idea, 2026-09-21); (2) the verifier-gated response plan already on the roadmap (answer only when the trained verifier matches, whatever triggered the wake) — a different mechanism, addresses this as a side effect once it exists. Both are after-beta3, alongside the verifier retraining work.

### KI-068 — Desktop conversation history never reaches the phones: push rejected as too large (fixed)
**Status:** Fixed on `v1` (2026-09-19): the marker is persisted per peer (`zynk_conversation_push_state`), advanced only after the peer accepts a push, and a push carries at most 300 messages; the receiving cap is raised to 32 MB in rebuilt peers. Harness tests b08c (marker survives a restart) and b08d (a backlog arrives over cycles, nothing duplicated). Found 2026-09-19 on e1273a1. Desktop log: `Conversation sync failed (non-fatal): Conversation push rejected by peer: 413 Payload Too Large`, once per phone.  
**Affected:** Any device with a large conversation history syncing to a peer.  
**Description:** The "what changed since the last push" marker for conversations is kept in memory only, so the first sync after the app starts has no marker and sends everything (up to 500 sessions and 5,000 messages) in one request. The receiving side caps a request at 2 MB (the web server default); the desktop's 1,886 messages exceed it. The memory sync in the same cycle succeeds and advances the marker, so the next cycle is incremental again and the backlog is silently never sent.  
**Fix:** persist the marker per peer and advance it only after a successful push; a first-ever backlog goes over a few cycles.

---

### KI-067 — A file downloaded into ZynkbotShare does not appear in the phone's Files app (fixed)
**Status:** Fixed on `v1` (2026-09-19), verified on the Pixel 2026-09-20: downloads land in the Zynkbot storage location, which the Files app lists directly from the app (see KI-015), so the media index is no longer involved. An earlier same-day fix asked Android to index the file.  
**Affected:** Android.  
**Description:** Downloads are written to a `.part` file and renamed. Android's media index, which the Files and Gallery apps list from, failed to record the rename (`MediaProvider: Database update failed while renaming …jpg.part`), so the file was on disk but not shown anywhere but Zynkbot's own share list.  
**Fix:** `AndroidPaths.scanFile(path)` bridge calling `MediaScannerConnection.scanFile`, called from the download path and from the Add-file copy.

---

### KI-066 — About me timeline shows a date in the future for a memory that has none (fixed)
**Status:** Fixed on `v1` (2026-09-18): an event date after the day the memory was said is dropped; About me states how many memories have no date.  
**Affected:** All platforms; any memory whose date the model inferred wrongly.  
**Description:** `memory_extras::validate_event_date` accepts any date up to two years after the day the memory was said, so a hallucinated or mis-inferred future date passes and the timeline sorts it to the top. The prompt asks for "the date the thing HAPPENED".  
**Fix:** bound the date to the day after it was said (plans stay undated for now); one line plus a test. Also make About me state how many memories have no date, so a short timeline is not read as missing memories.

---

### KI-065 — "New conversation" never started a new conversation (fixed in 0.9.6-beta2)
**Status:** Fixed in 0.9.6-beta2 (9792abc), verified on Linux, Windows (nine-step test with the tester at the keyboard) and the Pixel, 2026-09-14.  
**Affected:** Every platform since History shipped.  
**Description:** The button titled "Start a new conversation" only emptied the screen; the thread id never changed, so every later message — typed, dictated or hands-free — was appended to the thread the user thought they had left. History showed one thread holding several conversations and no previous one to go back to (GitHub #4, tester email 2026-09-14).  
**Fix:** New creates a fresh thread; a typed thread is listed in History from its first message; threads can be renamed; message counts are exact and repaired at startup; empty threads are listed only while current.

---

### KI-064 — Repeating crash "Unable to start service SyncForegroundService" on Android 12+ (fixed in 0.9.6-beta2)
**Status:** Fixed in 0.9.6-beta2 (9792abc); tester on Android 17 reports no crash since (GitHub #25, 2026-09-16).  
**Affected:** Android 12 and later, all builds up to 0.9.6-beta1; seen on a tester's Pixel 9a (Android 17) and Matt's Pixel 10 Pro XL.  
**Description:** The sync service returned `START_STICKY`, so after Android reclaimed the app's memory it re-created the process just to restart the service, with the app in the background — where `startForeground()` is refused (`ForegroundServiceStartNotAllowedException`). The refusal was uncaught; the app crashed, Android scheduled another restart, and it crashed again, on its own, with nobody using the app.  
**Fix:** the service declines a restart with no intent and is no longer sticky; the call is wrapped; the wake-word service's catch (which took only `SecurityException`) and both `startForegroundService` callers are guarded the same way.

---

### KI-063 — Personal wake-word verifier enforcement suspended: it rejected most of its owner's real triggers and is not a voice lock (fixed in 0.9.6-beta4, 2026-10-17)
**Status:** Fixed in 0.9.6-beta4 (2026-10-17): enforcement is decided by the profile itself. A profile lists the user ids it enforces for (`owners`; `*` means whoever owns the phone). `WakeVerifier.enforcesOn()` compares that list with the phone's `.zynk_user_id`; a wake the verifier scores below its threshold is dropped only when the list matches, otherwise it is logged as "verifier would reject, log-only" and goes through (`WakeWordService.kt`). A profile the phone trains from its own clips gets the owner id written in when, on clips it did not train on, it keeps at least 90% of the owner's wakes and stops at least 90% of the negatives (`WakeVerifierTrainer`, `AUTO_ENFORCE_KEEP` / `AUTO_ENFORCE_STOP`), or when the profile it replaces already enforced here; a retrain never switches enforcement off. Below that bar the `owners` list is empty and the profile only logs. The profile built into the APK (`assets/wake-word-models/hey_zynk_verifier.json`) is in the v3 format and lists one owner id again, so the emptied list from 6d7fc85 is gone. Was: open, enforcement off since 6d7fc85 (`owners` emptied).  
**Affected:** The developer's phones only (it never enforced for testers).  
**Description:** In use the v2 verifier accepted 4 of 17 real "Hey Zynk"s (scores mostly ≤ 0.02, a few 0.84–0.98, nothing between). Offline analysis on 2026-09-15 found the cause: 1,536 of its 1,728 inputs are the 16 embeddings in time order, so it learned *where in the window* the phrase sat in the 33 training clips; shifting the window by one 80 ms frame lost 3 of 33 clips, three frames lost 23. With a second tester's clips it also accepted 7 of his 31 triggers, so it separated "someone said Hey Zynk" from noise, not one voice from another.  
**Fix:** the shift-invariant mean/max form (192 numbers) keeps the accuracy without the collapse and is what the phone now scores (v3 format, `v1` 14a29d9); the profile is trained on the phone from its own clips (roadmap). Present it as a TV/other-people filter, not security: about 6% of another voice gets through.

---

### KI-062 — Hands-free web search never runs when "auto-execute in voice sessions" is off (fixed)
**Status:** Fixed on `v1` (2026-09-17): the setting is mirrored to the Rust core (`voice_prefs.json`) and the hands-free path runs the search and answers from it. With the setting off it still asks, by design.  
**Affected:** Android hands-free path.  
**Description:** With auto-execute disabled the model answers "let me look that up for you" (it emitted `WEB_SEARCH_NEEDED`), but in the voice path there is no button to confirm, so the search is flagged and never run; asking again gets "not yet — I flagged it".  
**Fix:** in hands-free turns either run the search when the setting allows it, or have the reply say plainly that searches are off in voice mode; never promise one.

---

### KI-088 — "Set a timer for two and a half minutes" set no timer; the model said it had (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-07 in both parsers (`useVoiceSession.js` and `VoiceCommands.kt`): spoken fractions and articles are normalized before the timer patterns run — "two and a half minutes" → 2.5, "a minute and a half" → 1.5, "half an hour" → 0.5 hour, "a minute" → 1 minute, "and a quarter" → .25. Jest covers the phrases.
**Affected:** Every build before this one, typed and spoken, Android and desktop.
**Description:** The number words were converted ("two" → 2) but "2 and a half minutes" matched no timer pattern, so the request went to the model as ordinary chat. The model replied as if it had set the timer, and the memory extractor then stored "Timer set for two and a half minutes" as a memory. Found by Matt on the Pixel during the sync pass (he was timing test G25). The stored "timer" memories are noise and should be cleaned up in the memory relationship audit.

### KI-061 — A timer set hands-free while the phone is asleep is confirmed but never fires (fixed 2026-10-25, branch `timer`)
**Status:** Confirmed fixed by Mike in 0.9.6 (GitHub #29 closed 2026-11-05). Fixed by Zynkbot's own timer (`ZynkTimer`): the deadline is an exact alarm of our own, not a clock-app intent, so it rings with the phone asleep and the app closed. GitHub #29 (2026-09-17) had three problem reports; app open and awake worked, screen-off did not. Needs the "Alarms & reminders" permission, offered on the Voice page; without it the old clock-app path is used. Verified on the Pixel 10 Pro XL 2026-10-25 (screen off, 1-minute timer rang and spoke).  
**Affected:** Android hands-free path with the screen off (assistant session over the keyguard).  
**Description:** "Set a timer for 60 seconds" is parsed natively and confirmed aloud ("timer set for 1 minute"), but no timer appears or rings. Hypothesis to confirm from the attached reports: the `AlarmClock.ACTION_SET_TIMER` intent is fired from the session with the phone locked, and the clock app either refuses the start from the background or shows its own UI over the keyguard where nothing completes; the confirmation is spoken before the result is known.  
**Fix:** read the reports; confirm the start result before speaking; if the clock app cannot take the intent from the keyguard, keep the timer in the app (foreground service with its own alarm) and say so.

---

### KI-060 — An edited memory reverts after sync: the old version returns beside the new one (fixed)
**Status:** Confirmed fixed by Mike in 0.9.6 (GitHub #28 closed 2026-11-06). Fixed on `sync-rebuild` 2026-10-01 (`e1bc0ec`, b05): an edit keeps its `sync_id`, so the peer updates its copy. Was: open — GitHub #28 (2026-09-16); GitHub #13 (2026-08-27) showed the same on an edit that reached Linux but not Android.  
**Affected:** Any two devices syncing memories.  
**Description:** After editing a memory in the Memory Manager the edit is saved, and later the pre-edit version reappears so both are listed; the user has to delete the old one. Most likely a peer that still holds the old row pushes it back on its next sync, and the receive path does not compare `updated_at` (or the content hash changed, so the old row looks like a new memory).  
**Fix:** part of the ZynkSync rebuild (KI-028): last-writer-wins on `updated_at`, and an edit carries the old hash as a tombstone.

---

### KI-059 — "Remembered on request" filter in the Memory Manager never shows anything (fixed)
**Status:** Fixed on `v1` (2026-09-18): the Memory Manager window now asks for the requested ids and tags the list, as the sidebar did.  
**Affected:** All platforms since the filter shipped (0.9.6-beta1, 736ef02).  
**Description:** The sidebar list (`MemoryManager.jsx`) asks the backend which memories carry the "requested" mark and tags them; the full Memory Manager window (`MemoryManagerModal.jsx`), where the checkbox filter lives, fetches its own list and never asks, so `mem.requested` is always missing and the filter matches nothing. About me shows the same memories because it queries the mark directly.  
**Fix:** call `list_requested_memory_ids` in the modal's fetch and map the flag, as the sidebar does; three lines plus a test.

---

### KI-058 — A request died with no reply when a stored memory contained a multi-byte character at a byte-60 boundary (fixed on `voice`, 2026-09-13)
**Status:** Fixed and verified on the desktop (CI 34777233423 build, 2026-09-13 15:4x): the same translation request that had panicked was answered in 8 s, with the culprit memory — a chilli recipe holding an emoji, a curly apostrophe and an em dash near byte 60 — recalled and previewed safely. Verified on the Pixel the same afternoon with the same request (APK 1ae94bf5…).
**Affected:** All platforms, any backend. Trigger: a recalled memory whose text has a non-ASCII character (an em dash, an accented letter) spanning byte 60; the request thread panicked and the user saw nothing.
**Description:** `conversation_engine.rs` cut a log preview of each recalled memory with a byte slice (`&text[..60]`); Rust panics when a slice ends inside a multi-byte character. Seen 2026-09-13 15:1x on the desktop: a Spanish translation request pulled in a memory with "—" at bytes 59..62, the tokio worker panicked ("end byte index 60 is not a char boundary"), and the reply never came. Three similar slices in `commands/chat.rs` (`&fact[..fact.len().min(80)]`) had the same latent fault.
**Fix:** character-based previews (`chars().take(n)`) in all four places; a crate-wide scan found no other byte slices on user text (device ids and hashes are ASCII).

---

### KI-057 — A false wake-word trigger produced a memory: Whisper hallucinated "Aum. Namaste. Thank you." from fan noise, the model answered it, and the extractor stored "gratitude greeting" (open)
**Status:** Open, seen 2026-09-13 14:15 on the Pixel (Whisper engine, air conditioner running, verifier log-only). Not a sync bug; the junk memory then synced correctly to all four devices. **2026-10-25:** the extraction side is narrower since the pipeline rewrite: "greetings and thanks are not facts" is in call 2's rules, a fact under three words is dropped, and the raw transcript is never stored as a memory (until 2026-10-24 a cloud reply with no fact line stored the user's message verbatim, which is how most hands-free junk, television lines included, reached the Memory Manager; those rows were deleted from the developer's own database on 2026-10-24). The wake-side causes (false trigger, Whisper on a hum, verifier log-only) are unchanged. Hands-free memories are still stored and still marked `hands_free` so they can be reviewed as a group; Matt's decision 2026-10-24: hands-free turns are not to be blocked from memory.
**Affected:** Hands-free turns on the OpenAI Whisper engine in steady noise (Vosk produces no words from a hum, so it does not do this); any small model that extracts eagerly.
**Description:** Three things lined up: the wake word fired on the air conditioner; Whisper turned the hum into words (KI-029); the turn was answered and the extractor decided the "greeting" was a personal fact. Strict mode only began after the third misfire, a minute later. Related: the same session produced a second "favorite pie is cherry" memory (id 2, namespace personal, 14:12) from a turn that merely *mentioned* the earlier one (id 1, kitchen, 13:58) — the write-time consolidation item on the roadmap, not a sync fault.
**Fix candidates:** skip memory extraction for a hands-free turn whose transcript came from Whisper with no speech-energy evidence (the endpointer knows whether speech ever crossed the onset); treat a transcript of ≤3 words as not extractable; and the roadmap's write-time consolidation for the near-duplicate.

---

### KI-056 — An Anthropic key created at organization level fails: the API now requires an `anthropic-workspace-id` header for keys not scoped to a workspace (open)
**Status:** Open, found 2026-09-13. Workaround: create the key inside a workspace in the Anthropic Console (the key page shows which workspace it belongs to), or keep using a workspace-scoped key.
**Affected:** Anthropic backend, any platform, for keys created without a workspace.
**Description:** A freshly created key returned HTTP 400 `invalid_request_error: "This API key is not scoped to a workspace, so this request must include the anthropic-workspace-id header…"` on a minimal `/v1/messages` call; the previous key (workspace-scoped) returned 200 on the identical call. The app never sends that header, and its error message to the user did not carry the API's explanation, so it looked like a bad key.
**Fix:** an optional `ANTHROPIC_WORKSPACE_ID` in Settings → API Keys, sent as the header when present; and surface the API's own error text in the reply so the user can act on it. Both small.

---

### KI-055 — A device that pairs after the keys were saved never receives them (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-01 (`d789eec`, b02): keys are queue rows; a device gets them all on first contact; the newest value per key wins. Was: open, found on the four-device first-time-user run 2026-09-13. Not a beta blocker; the button works.
**Affected:** Every new device in the natural order: keys entered on the desktop first, phone paired afterwards.
**Description:** Keys leave a device in exactly two cases — `set_api_key` pushes the one key just saved to the peers that exist at that moment, and the "Push to all devices" button pushes everything. Pairing itself pushes nothing in either direction. On 2026-09-13 the desktop had its Anthropic key saved at about 13:45; both phones paired at 13:49 and 13:50 and showed no keys; the OnePlus log has no "Received API key push" after pairing. Matt pushed by hand.
**Fix candidates:** after `handle_verify_pairing` accepts a client, the host pushes its allow-listed keys to that one device (the push code exists; it needs a single-peer variant); or the client asks for them once after adopting the host's identity. First-run guides should say "pair, then keys arrive" — today they arrive only if entered later or pushed by hand.

---

### KI-054 — Windows installer put the program in the app's own data folder (fixed on `voice`, 2026-09-13; first installer with the fix is the next CI run)
**Status:** Fixed in `tauri.windows.conf.json` (`bundle.windows.nsis.installMode: "perMachine"`); the installer from CI run 34723074602 still has it.
**Affected:** Every Windows install from the NSIS installer so far.
**Description:** The per-user NSIS installer targets `%LOCALAPPDATA%\Zynkbot`; the app stores its data in `%LOCALAPPDATA%\zynkbot` (`dirs::data_local_dir()/zynkbot`). Windows paths are case-insensitive, so they are one folder: after install, `app.exe`, `uninstall.exe` and the Vosk DLLs sat beside `zynkbot.db`, `.env`, the TLS identity and the downloaded models (laptop, 2026-09-13). Verified on the laptop the same day: the NSIS uninstaller removes only the 20 files it installed and leaves `zynkbot.db`, `.env`, the TLS identity and the models in place (40 files / 5.75 GB before → 20 files / 5.59 GB after), and it confirms before removing anything. So no data was ever deleted by it, and existing Windows users need no special backup before upgrading; the collision remains wrong (program and data interleaved in one folder, and the app's own `uninstall.bat` "delete all data" would have removed the program too).
**Fix:** install per machine (`C:\Program Files\Zynkbot`, admin prompt at install), which cannot collide with a per-user data folder. Alternative rejected for the beta: renaming the data folder, which would strand existing installs' data.
**Also noted (not a bug, a cost):** the installer is unsigned, so Explorer shows SmartScreen's "Windows protected your PC" on first run (More info → Run anyway). A code-signing certificate is a purchase; roadmap, pre-1.0. Mike, GitHub #9 (2026-11-06): with 0.9.6 Windows Defender still blocks the install, and Trend Micro blocks it if left running during the install; both are the same unsigned-installer cost.

---

### KI-053 — Deleting a stale device entry disconnected the live phone at the same address (fixed on `voice`, 2026-09-13; shipped in 0.9.6-beta1; widened to every sync message in 0.9.6-beta4, 2026-10-17)
**Status:** Fixed in `expel_device` / `handle_notify_unsynced` (2026-09-13), shipped in 0.9.6-beta1 (2026-09-13; changelog: "removal notices name their target and are ignored by anyone else"). Since `266f871` (2026-10-01, b21) every outbox message also names its target device id (the `x-target-device-id` header, `sync_outbox.rs`) and any other device refuses it with 421 (harness test 21), closing the class; shipped in 0.9.6-beta4 (2026-10-17).
**Affected:** Any mesh with a ghost entry (KI-050) — i.e. any phone that has been reinstalled — when someone deletes the ghost from another device.
**Description:** Expelling a device sends every other peer a cascade ("remove X") and, best-effort, tells the expelled device itself "I have unsynced from you" so its screen clears. That last notice is addressed by IP only. The ghost "Oneplus-453A" (yesterday's identity) had the same address as the live OnePlus, so the live phone received "the desktop unsynced from you", removed the desktop from its peer list and cleared its tombstones ("No peers remain"). The desktop still listed the phone, so from the desktop it merely looked as if the phone had gone quiet. Seen 2026-09-13 09:28:55.
**Fix:** the notice carries the intended `target_device_id`; a receiver whose own id differs ignores it (logged as "Ignoring removal notice addressed to …"). Recovery on affected builds: re-pair the live phone (code generated on the desktop, entered on the phone).

---

### KI-052 — First spoken line after the TTS engine connects is inaudible (fixed)
**Status:** Fixed on `voice` (2026-09-12, `45424bc`); verified on the Pixel: the spoken error line was heard on the first try after the fix.
**Affected:** GrapheneOS Pixel with its bundled TTS engine (`app.grapheneos.speechservices`); not reproduced on the OnePlus.
**Description:** On a fresh process the first `speak()` after the engine connected was reported played (engine logged time-to-first-audio; `speakNow` returned after 4.4 s) yet nothing came out of the speaker; the same line 30 s later was heard word for word. Seen as "no AI backend is configured" being silent on a fresh install.
**Fix:** `NativeVoiceAnswerer.engine()` plays a 150 ms silent utterance and waits for it before the engine is handed out.

---

### KI-009 — Unsyncing a device also removes the ZynkLink pairing (fixed)
**Status:** Fixed in this release  
**Affected:** Users who have both ZynkSync and ZynkLink active between the same two devices  
**Description:** ZynkSync and ZynkLink now maintain independent trust relationships via the `sync_paired` column. Unsyncing only clears the ZynkSync pairing; the ZynkLink pairing remains active. Unlinking only clears the ZynkLink pairing; the ZynkSync pairing remains active. Each can be revoked independently without affecting the other.

---

### KI-010 — ZynkLink pairing appeared in the ZynkSync device list (fixed)
**Status:** Fixed in this release  
**Affected:** Users who established a ZynkLink pairing without a ZynkSync pairing  
**Description:** Establishing a ZynkLink pairing would register the remote device in `zynk_devices` with `is_paired = 1`, causing it to appear in the ZynkSync panel as a paired sync device even though no sync pairing had been established. The `sync_paired` column now tracks sync pairings separately — ZynkLink-only devices no longer appear in the ZynkSync panel.

---

### KI-011 — Pre-existing memories are orphaned after first sync (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-01 (`7f8693f`, b07): on pairing, the joining device's rows move under the shared user id and are queued for the peers.
**Affected:** Users who have existing memories on a device before performing their first ZynkSync with a new partner device  
**Description:** When two devices sync for the first time, memories that already existed on the receiving device before the sync are not automatically merged or associated with the synced identity. They remain as orphaned records in the local database — accessible locally but not part of the synced memory set. New memories created after the first sync are handled correctly.  
**Workaround:** No workaround currently. Orphaned memories remain visible and usable in local conversation but will not propagate to other devices.  
**Fix target:** v1.0 — requires an identity merge step during the first sync handshake to adopt pre-existing memories into the synced namespace.

---

### KI-028 — Conversation history sync duplicates messages and silently skips some threads (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-01 (`e1bc0ec`, b08b, b09): rows are named by `sync_id`, so same-second messages are two rows and a deleted thread is deleted everywhere. Was: deferred to the ZynkSync refactor; not a beta blocker (testers should treat all sync behavior as untested until the refactor lands)
**Affected:** Any two devices syncing conversation history over ZynkSync (observed OnePlus 12R ↔ Pixel 10 Pro XL, 2026-09-07). Covers GitHub #4 (duplicate and stale history entries) and #12 (clearing history or memories does not propagate).
**Description:** Three separate defects in `zynksync.rs` combine to corrupt synced history:
1. *Skipped threads.* `get_modified_conversations` sends only sessions whose `last_active` is later than the last sync time, comparing the values as text. Rows written through the voice path used SQLite's `datetime('now')` format (`2026-09-04 17:51:12`) while the cursor is RFC 3339 (`2026-09-04T…`); a space sorts before `T`, so those rows always looked older than the cursor and were never sent. 40 of 156 sessions on the OnePlus never reached the Pixel. Build29 (migration 0010) normalizes every stored timestamp, but the cursor has already passed those rows, so they still will not sync on their own.
2. *Duplicates.* `receive_conversations_from_peer` skips a message only if one with the same `session_id`, `created_at` and `role` already exists. The same format mismatch defeated that check, so every resend inserted a second copy. The Pixel holds 328 rows for a thread whose counter says 162; the OnePlus holds 50 for one that says 30. `message_count` is not repaired, so the History panel under-reports.
3. *Resend on every restart.* The per-peer last-sync time is held in memory only, so each app restart resends the entire history, which multiplied the copies.
Deletions are not propagated at all (no tombstones), which is #12.
**Workaround:** None. Build29 stops new duplicates from forming for messages written after it. Migration 0011 (memory branch, 2026-09-07) removes the existing exact duplicates, repairs `message_count`, and adds a unique index so a resend cannot create a second row; skipped threads and non-propagating deletions remain until the outbox refactor.
**Fix target:** ZynkSync refactor (outbox model): durable per-peer send cursor, duplicate check keyed on `entry_hash` rather than timestamp text, tombstones for deleted sessions and messages, and a one-time migration that removes exact duplicate rows and recomputes `message_count`.

---

### KI-101 — After an app update, "Hey Zynk" does not answer until the app is opened, and the Z does not return until the assistant is re-selected or the phone rebooted (open; listener part fixed 2026-10-28)
**Status:** Listener restart fixed on `local-model` 2026-10-28 (`PackageReplacedReceiver.kt`). The Z part is a system behavior the app cannot force; the app now says so once after an update, with a tap that opens the assistant setting.  
**Affected:** Android, every build so far. Seen on the Pixel (GrapheneOS) after the 2026-10-28 install over a running app.  
**Description:** Installing a new build kills the running app. Two things do not come back on their own: (1) the Hey Zynk listener, a foreground service, stays stopped until the app is opened, so the wake word is heard by nothing — Matt said it six times to a silent phone; (2) the system does not re-bind Zynkbot's assistant service to the updated package even though Zynkbot still holds the assistant role and the `voice_interaction_service` setting still names it, so a wake is answered by the in-service path with no Z on screen (the log line is "Assistant service not bound … using in-service dictation"). Re-setting the setting (`adb shell settings put secure voice_interaction_service ai.containai.zynkbot/.ZynkAssistantService`), re-selecting Zynkbot under Default assistant, or a reboot makes the system bind it again.  
**Fix / workaround:** A receiver for the "my package was replaced" broadcast restarts the listener after every update. For the Z: after an update, if the Z does not appear, choose Zynkbot again under Settings → Apps → Default apps → Digital assistant, or reboot. Testers get this line in the release notes.

### KI-100 — The settings file could be cut to one line when the app was killed while saving (fixed 2026-10-28)
**Status:** Fixed on `local-model` 2026-10-28 (`env_file.rs`, `sync_outbox.rs`).  
**Affected:** Every platform up to beta 5. Seen on the desktop dev app: `~/.local/share/zynkbot/.env` went from 14 settings to the single line `ZYNK_MODEL_BACKEND=…` during a restart, and the app came back with no API keys.  
**Description:** Every write to `.env` (saving a key, choosing a model, a key arriving by sync) read the file, changed one line and wrote the whole file back in place. Two faults: a read that failed for any reason counted as an empty file, so the rewrite kept only the one line being saved; and the write truncated the file before filling it, so a kill at that instant (Android does this to background apps as a matter of course) left it empty or short. Either way the next write produced a one-line file and every key was gone from disk.  
**Fix:** The file is written to a temp file and renamed over the old one, the previous content is kept as `.env.bak`, a failed read is an error and never an empty file, and a rewrite that would shrink the file is refused. On top of that, at the start of every sync round the app puts back any key that its own `sync_secrets` table holds and the environment lacks, so a device that lost its file recovers on its own; that is how the desktop got its keys back.

### KI-099 — Facts from a message were lost when the next questions came quickly (fixed 2026-10-24)
**Status:** Fixed on `memory-types` by the memory job queue (`memory_jobs.rs`, migration 0023).  
**Affected:** Any backend; worst on a phone, where a message's background work takes minutes.  
**Description:** The background memory work ran as a spawned task per message that stepped aside for the user's next message and gave up after three interruptions. Four quick questions in a row lost the first one's facts outright (the dentist appointment, Pixel, 2026-10-24).  
**Fix:** each message becomes a row in `memory_jobs`; one worker runs the rows in order when the model is idle; an interruption leaves the row pending; a real failure retries up to four times; rows survive an app restart.

---

### KI-016 — Memory extraction produces "kitchen sink" summaries
**Status:** Addressed by the 2026-10-24 pipeline rewrite (branch `memory-types`), to be confirmed in use. Call 2 (`memory_prompts.rs`) lists up to three facts per message, one sentence each, "only what the message states, nothing guessed"; the last exchange is given to it only to resolve pronouns; a fact that shares no content word with the message is dropped. The compound one-line-per-message memory this entry describes is no longer produced.  
**Affected:** Memory quality overall  
**Description:** When the user says something focused and short (e.g., "I am using a VPN but I want to use a VPN with X, I don't trust it"), the extraction LLM sometimes pulls in unrelated context from earlier in the conversation and produces a single memory containing many unrelated facts (dictation habits, gaming usernames, device names, and the actual new fact all in one memory). This dilutes the memory's embedding across topics, weakens semantic search accuracy, and — as a downstream effect — prevents the relationship-detection pipeline from finding thematic links because low similarity scores filter the memory out of candidate pairs before the LLM classifier ever sees them.  
**Example:** Memory 346 (mentions dictation, iPhone 13, OnePlus 12R, Clash of Clans, VPN) had cosine similarity 0.22 with memory 347 (focused on ProtonVPN configuration) — well below the candidate-pair threshold. The two obviously belong linked but never got classified.  
**Fix target:** Tighten the extraction prompt to keep extracted content close to the current turn's actual new information; explicitly discourage re-stating already-stored facts.

---

### KI-017 — Memory extraction duplicates already-stored facts
**Status:** Partly addressed by the 2026-10-24 pipeline rewrite. Within one message, a restatement of a fact already taken (`restates`, four fifths of its content words) and a near-duplicate by embedding (cosine ≥ 0.86) are dropped before storage. Across messages the storage path's duplicate check (>93% cosine or >98% hybrid) is unchanged, so a re-stated old fact in a new message can still be stored as a second memory; the conflict and `updates` links are the tools for that case.  
**Affected:** Memory quality; contributes to KI-016  
**Description:** The extraction step includes previously stored facts in the output of a new memory rather than treating them as already-known context. Example: memory 346's nearest neighbor is memory 341 at cosine similarity 0.81 — because 346 re-states most of 341 (dictation, iPhone 13, Clash of Clans) alongside the new VPN fact. Near-duplicate memories inflate the DB, weaken retrieval precision, and cause link-detection to waste time on redundant candidates.  
**Fix target:** Extraction prompt should treat retrieved memories as "already known, do not restate — only capture what's new in this turn."

---

### KI-015 — Android scoped storage blocks scan of files created by other apps (fixed)
**Status:** Fixed on `v1` (2026-09-19), verified on the Pixel and the OnePlus 2026-09-20: the share folder is Zynkbot's own storage location, published to the Files app and every app's Share menu (`ZynkShareProvider`, `ShareReceiverActivity`); every file that enters is written by Zynkbot, so nothing is invisible. Tested: Share to Zynkbot from the Files app (8 files, sizes intact), listing from the linked phone, → KB with a working query, Save… landing in the folder, a 17 MB PDF each way. The picker-only design below is what shipped before.  
**Affected:** Android 11+ devices using ZynkLink file sharing or the Knowledge Base  
**Description:** Files placed into `Downloads/ZynkbotShare/` by apps other than Zynkbot are invisible to Zynkbot's directory scan under scoped storage. Until 2026-09-07 the app declared and requested `MANAGE_EXTERNAL_STORAGE` ("All files access") to see them; Google Play only grants that permission to file managers and similar, so it was removed.  
**Resolution:** files enter ZynkbotShare through the in-app **Add file** picker (`AndroidPaths.pickFile`, which copies the file into the folder) and the Knowledge Base through **Add files** in the KB Manager (`AndroidPaths.copyToKnowledgeBase`, which copies into the app-private KB folder). Files dropped into the folder by other apps remain invisible; that is now expected behavior and is documented in INSTALLATION_TROUBLESHOOTING.md.  
**Impact:** none for users who add files from inside the app.  
**Note (2026-09-19, e1273a1):** confirmed again on the OnePlus: 19 files in the folder, 1 visible (the one added with ➕ Add file); the other 18 were moved in with the My Files app. The scan now logs the skipped names, and the Link panel says only ➕-added files show. The full fix (folder access through the system picker, SAF) stays on the roadmap.

---

### KI-070 — A file in a subfolder of a Windows share was listed as one oddly named file (fixed)
**Status:** Fixed on `v1` (2026-09-22), shipped in 0.9.6-beta3. Verified between the Windows laptop and the Linux desktop.
**Affected:** Anyone sharing from Windows to a Linux or Android device over ZynkLink.
**Description:** The share manifest stored each file's path using the host's own separator, so a Windows host recorded `sub\file.txt`. Linux and Android treat a backslash as an ordinary filename character, so the peer showed one file with a strange name instead of a folder containing a file. One of six files in the laptop's manifest was affected.
**Fix:** `portable_relative_path()` in `zynklink.rs` joins the path's components with `/` rather than replacing separators, so a backslash that is genuinely part of a Linux filename survives. Four unit tests cover it, two of them platform-gated.

---

### KI-071 — The ZynkLink Refresh button's status appeared far from the button and vanished (fixed)
**Status:** Fixed on `v1` (2026-09-22), shipped in 0.9.6-beta3.
**Affected:** Every platform with the ZynkLink panel.
**Description:** Pressing Refresh wrote "Refreshing…" and then "✓ Refreshed" to a message area at the bottom of the panel, which cleared after two seconds. Users pressing the button at the top of the panel did not see it.
**Fix:** the button shows its own state and returns to "Refresh" after two seconds.

---

### KI-072 — Another device saw a stale file list until the sharing computer opened its own ZynkLink menu (fixed)
**Status:** Fixed on `v1` (2026-09-22), shipped in 0.9.6-beta3. Verified by a tester moving a file into the laptop's share and seeing it on the desktop after a Refresh.
**Affected:** Anyone adding files to a shared folder outside the app.
**Description:** The file list served to a peer came from the stored manifest, which was only rebuilt when the sharing device opened its own ZynkLink panel, pressed Rescan, added a share, or received a download. Files moved into the folder by the Files app or Explorer stayed invisible to every other device through any number of Refreshes.
**Fix:** `handle_zynklink_files` rescans the share before answering, throttled to once per five seconds per share so that several devices opening "Shared With Me" at once do not each trigger a directory walk.

---

### KI-074 — A stale device entry at a device's own address makes it pair with itself
**Status:** Mitigated 2026-10-01 (`266f871`): a message addressed to another device id is refused, so a self-row can no longer receive anything. The row itself is still purged at startup (`purge_self_referential_devices`). Was: part of the ZynkSync refactor, not separate work: the introduction path is being rewritten there. Recorded so it is not rediscovered. Workaround: delete the stale entry.
**Affected:** Any device re-paired after a wipe or reinstall while other devices still list its old identity.
**Description:** A reinstall mints a new device id (KI-050), so peers keep an entry for the old one at the same address. Mesh introduction then tells every known peer about the newcomer, skipping the newcomer by id; the stale entry has a different id, so the introduction is sent to the newcomer's own address. The receiving handler checks that the introducer is trusted and that the device is not already paired, but never that the introduced device is itself, so it adds itself as a peer. Writing a sync timestamp for that pair then fails the `zynk_device_pairings_order` check constraint (the two ids in a pair must differ), once per sync cycle. Seen on a Pixel 2026-09-22, logging the failure every minute.
**Impact:** Wasted sync cycles and a recurring error in the log. Nothing is lost or duplicated; the pairing row is never written.

---

### KI-075 — A freshly installed desktop does not receive the other devices by introduction (fixed in 0.9.6-beta4, 2026-10-17)
**Status:** Fixed in 0.9.6-beta4 (2026-10-17; code on `sync-rebuild` 2026-10-15): the host now tells its existing peers about a joining device *before* it answers the joiner (the joiner's own introduction used to race that notice and lose: 401 from the OnePlus, laptop invisible to it until restarted); the joiner lists every introduced peer at once and retries a refused introduction twice (harness b32; the pairing-verify handler in `zynksync.rs`). Remaining limit, outside the fix: each notice to a peer has a 3 s timeout and the host does not retry one that fails (logged "offline during introduction"), so a peer that is asleep through all of that still learns of the new device only on its next contact or after a restart (`load_devices`). Workaround for that case: restart the app, or pair the two directly.
**Affected:** A device reinstalled or set up fresh while its peers still hold its old identity.
**Description:** Observed 2026-09-22 after installing the beta3 binaries on a fresh Linux desktop and pairing from the Pixel. The desktop did not learn about the other devices through mesh introduction and had to be paired to each by hand. Same underlying cause as KI-074: introductions are addressed against a peer list that still holds the old identity, so they reach the wrong entry. Seen again 2026-10-06 the other way round: the laptop was asleep when the wiped OnePlus was introduced on 10-02 and never learned its new identity; the two could not sync until the laptop was removed and re-paired (I33/I34). A retry of missed introductions is designed (host re-sends on its next successful contact) and on hold until after the manual pass.

---

## Debug Logging

### KI-192 — A problem report named the place of a weather question (found 2026-12-16 in a report Matt saved on the desktop; fixed the same day)
**Status:** Fixed in the code (2026-12-16); in the next build.  
**Affected:** Any report built within 300 log lines of a weather question, with the conversation box ticked or not. The place is often the person's home, and it can come from a memory.

Matt saved a report as a file and asked whether it was right. It was, except for one line: `[Weather] answered from Open-Meteo (Now, place Some("…"))`. Everything else the report promises held: no address, no key, every memory title and the message text gone.

**Fixed.** The line says only whether a place was named. The message for a place that cannot be found no longer repeats it, and a failed request no longer prints its address, which held the place or its coordinates (`weather.rs`, `without_url`). For lines already in a device's log, the report removes the place (`app_log::scrub_memory_text`, three rules, applied to every report). Tests: `app_log::scrub_tests`.

**Also, ids cut short (Matt, 2026-12-16: "Go fix the problem reports").** A report made soon after the app started carried the user's id, the device's id and the fingerprint of the device's certificate, from the lines the app prints at start. None is a secret, but whole they tie every report to one device. A report now carries the first eight characters of an id and the first four pairs of a fingerprint, with the box ticked or not, and its heading says "ids cut short" (`app_log::shorten_ids`, `report::report_log_line`). The log on the device keeps them whole. Device names stay: the sync lines name devices throughout, and a report about sync is unreadable without them.

### KI-082 — Nothing was logged to disk; a failure left no trace once the report buffer cycled (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-06. Every line the app prints is also appended to `<app data dir>/logs/zynkbot.log` on every platform, rotating at 5 MB with three generations kept (`zynkbot.log`, `.1`, `.2`). The app names the file at startup (`[Log] On-disk log: …`) and every problem report names it too.
**Where the file is:** Linux `~/.local/share/zynkbot/logs/zynkbot.log`; Windows `%LOCALAPPDATA%\zynkbot\logs\zynkbot.log`; Android `/data/data/ai.containai.zynkbot/files/zynkbot/logs/zynkbot.log` (readable with `run-as` on a debug build; on a release build only "Report a problem" reaches it).
**Affected:** Every build up to `fb3fc15`, all platforms.
**Description:** On 2026-10-05 a `Remember:` typed on the Windows laptop with the local model stored nothing and left no extraction status. By the time anyone looked, the only record, the 800-line in-memory buffer behind "Report a problem" (`app_log.rs`), had been cycled through by sync messages, and the `Zynkbot.log` under `%LOCALAPPDATA%\ai.containai.zynkbot\logs` had been empty since 2026-09-22: that file belongs to `tauri-plugin-log`, which is only enabled in debug builds and only receives `log::` records, which the app never emits (everything is `println!`). The failure could not be investigated and did not reproduce.
**Privacy:** the file holds the same lines the terminal or logcat would, which includes what the user typed. Redaction and the user-text scrub apply to reports, which leave the device; the file does not leave it. Elder Mode's redaction work (roadmap) should decide whether the on-disk log needs the same scrub.

### KI-006 — Verbose debug output in development builds (fixed)
**Status:** Fixed  
**Description:** Several `println!` statements in `lib.rs` and `zynksync.rs` dumped full LLM responses and raw HTTP payloads to the terminal. Gated behind `#[cfg(debug_assertions)]` — silent in release builds, visible in `cargo tauri dev`.

---

## Mobile UI

### KI-195 — A spoken answer with a web address read the address out a character at a time, and the Stop was gone when the app was opened (Matt, OnePlus, 2026-12-16; fixed the same day; the address part seen working by Matt that evening: "seems to work perfect"; the Stop seen working by Matt on 17 December; the listener not yet seen)

**What happened.** A "Hey Zynk" question that needed a web search got an answer with a web address in it. The phone's voice spelled the address out one character at a time. Matt opened the app to stop it and the "Stop speaking" bar of KI-187 was not there.

**What the phone's log shows (times, counts and fixed wordings only).** The turn began at 21:02:16. At 21:03:41 the log has "The wait for the speech engine ran out with 10 sentences still unsaid": 14 sentences had been handed to the engine, 5 begun and 4 finished, and the engine had made 65.4 s of sound. The app came to the front at 21:04:09, 28 seconds after that line.

**Two causes.**
1. `cleanForSpeech`, on the phone and on the page, took the address out of a Markdown link and kept its text, but left an address that stood by itself. The speech engine reads such a thing character by character.
2. The answerer waited 60 seconds for the engine after the reply was complete, whatever the engine was doing. When that ran out it reported "not speaking", and the page's Stop follows that report. The engine went on with what was queued. Any answer longer than a minute lost its Stop this way; the address only made the answer long.

**Fixed (2026-12-16).**
- An address that stands by itself is said as the name of its site: "example.com" for the whole of "https://www.example.com/news/…". The chat keeps the whole address. Same rule in `SpeechText.withoutAddresses` (Kotlin) and `cleanForSpeech` (`useVoiceSession.js`).
- The wait lasts as long as the engine gives a sign of speech (a sentence begun or finished, sound made, or the engine reporting that it speaks). It ends early only after 60 seconds without any, or at 20 minutes in all, and then the engine is silenced, so speech does not go on after the Stop has gone (`SpeechWait`, `SentenceSpeaker.awaitIdle`).
- Tests: `SpeechTextTest.kt` (6), two in `useVoiceSession.test.js`.

**A third fault in the same log, fixed with it.** The assistant's window closed at 21:02:57 while the answer was still being spoken, and a closing window ended the turn: the listener for "Hey Zynk" was open again during the phone's own speech. One detection followed at 21:03:16 and the owner check refused it. Matt, the same evening: "go ahead and do the listener fix as well." Now a window that closes during a spoken answer leaves the turn open, and the answerer ends it when the speech ends (`NativeVoiceAnswerer.endTurnWhenSpoken`, `speechEnds`). The three-minute watchdog on a turn does not close one whose answer is still coming out of the speaker (`SpeechWait.turnExpired`, one test); it gets the 20 minutes of the longest answer and no more.

### KI-187 — A spoken reply could not be stopped from the app when the app was opened while it spoke (Matt, Pixel, 2026-12-12; fixed the same day, not yet seen on a phone)

A "Hey Zynk" reply is being spoken, the app is then opened, and no Stop is to be seen; tapping the dictation button once does stop it.

**Cause, read from the code.** A Stop was drawn only in the row of symbols under the latest reply already on screen, which during a spoken turn is the reply before it, or as a "Reading aloud…" line when the thread was empty. And the page learned that the phone was speaking from a push (`window.__nativeSpeaking`) and from a re-read on `visibilitychange`, never on its first load, so an app opened fresh during the reply showed no Stop at all. The push itself was registered only when the page started the listener, so a reply that began before that, or with "Hey Zynk" off, pushed to nothing.

**Fix.** Whenever Zynkbot is speaking, by the app's own voice or the phone's, one red bar, **Stop speaking**, is just above the message box (`App.jsx`, `.stop-speaking-bar`); the "Reading aloud…" line is gone, and the reply before a hands-free one is no longer marked as the one being read. The page asks the phone once on load whether it is speaking, and while it is, asks again each second, so a lost "finished" cannot leave the bar on screen (`useVoiceSession.js`). The push is registered when the page is created (`MainActivity.onWebViewCreate`). The red Stop in a reply's own row stays for a reply the app itself is reading.

Tests: six that run the whole page against a stand-in phone (`App.stopSpeaking.test.jsx`): opened while already speaking, begins and ends, the press, a lost "finished", an empty thread. Not yet seen on a phone.

### KI-040 — Black screen when returning to the app after a while away (fixed; third fix verified on both phones 2026-09-13)
**Status:** Fixed. The second fix (visibility blink on first focus) worked on the GrapheneOS Pixel (fresh install 2026-09-12) but not on the OnePlus (OxygenOS, fresh install 2026-09-13): there, the next permission prompt lands on top 70 ms after the return and the WebView's renderer still produced no frame. Third fix (`670f411`): on the first focus after resume, pause/resume the WebView so its compositor re-attaches, blink it, and force a page paint from inside with a resize event — run immediately and again 400 ms later. Verified on the OnePlus (fresh onboarding, 2026-09-13 09:1x) and on the Pixel (fresh onboarding, 13:48). History below.
**First fix (2026-09-11) was not enough:** on a fresh OnePlus install on 2026-09-12, coming back from the assistant-settings screen still showed black until the first tap. Second fix on `voice` (2026-09-12).
**Why the first fix missed:** it invalidated the WebView from `onResume`, but Android recreates the window surface after `onResume`, so the invalidate could land before there was a surface to draw into; nothing scheduled a frame once the surface appeared, and the first touch was what finally forced one.
**Second fix:** `onResume` sets a flag; the first `onWindowFocusChanged(true)` after it, which fires only once the window is attached with its surface, consumes the flag and does a one-frame visibility toggle on the WebView, forcing the compositor to render without input. Once per return, so no blink on ordinary focus changes.
**Description:** Android drops the window surface while another activity is up for long (16 s in Settings during onboarding did it). On return the WebView did not draw into the new surface until a touch generated input, so the app sat black. Tauri's base activity only resumes plugins.
**Fix:** `onResume` calls the WebView's `onResume`/`resumeTimers` and posts `requestLayout`/`invalidate`. Resume-side only: pausing the WebView in `onPause` would stop the JS the hands-free path relies on while the app is in the background.

---

### KI-018 — ZChat emoji picker overflows the screen on narrow Android phones (fixed)
**Status:** Fixed on `voice` (2026-09-11) — the grid was `repeat(7, 1fr)`, and `1fr` cannot shrink below min-content, so at ~360 dp (the most common Android width; the OnePlus 12R under its display-size override) it ran past the modal; now `repeat(auto-fit, minmax(36px, 1fr))`, six columns at 360 dp. The System Controls header had the same squeeze (Voice/Report labels spilling below their buttons); fixed the same day.  
**Affected:** Android users tapping the 😊 button in ZChat on phones with narrow screens (~360–411px CSS width)  
**Description:** The emoji picker in `ZChatModal.jsx` renders an inline grid of emoji buttons above the input row. It has no width cap or horizontal scroll container, so on a narrow phone the grid runs off the right edge of the screen — the leftmost emojis are visible but the rest can't be reached because the panel isn't scrollable. The Tab S3 (wider screen) shows the full row and works normally.  
**Fix target:** Two reasonable directions. (a) Constrain the picker to the modal width with `max-width: 100%; overflow-x: auto; flex-wrap: wrap;` and enlarge the touch target — keeps a consistent Zynkbot picker on desktop and mobile. (b) Hide the picker button entirely on Android (`{!isAndroid && ...}` around the 😊 button, same pattern as the VoiceButton fix in v0.9.4 hotfix). Android keyboards already expose a full emoji set via the keyboard's emoji key — duplicating it in-app is redundant and the phone's picker is better. Preferred: (b) on mobile, keep the small in-app picker on desktop where OS emoji entry is clumsier.

---

### KI-077 — Back closed the app and silently killed the sync server (fixed)
**Status:** Fixed 2026-10-01 on `sync-rebuild` (`1401895`); verified on the OnePlus.
**Affected:** Both phones, every build before the fix.
**Description:** Zynkbot is one screen, so Back meant "close". Android finished the activity and Tauri's Android runtime then exited the whole process: the ZynkSync server, the auto-sync loop and the hands-free service's Rust side went with it. Android restarted only the Kotlin foreground service, in a process that never starts the server, so the phone neither served nor synced until the app was opened again. Found on the first outbox device pass, when a phone that had just been dismissed with Back dropped out of sync for twenty minutes.
**Fix:** `MainActivity.onBackPressed` sends the app to the background (`moveTaskToBack`), as Home does; the service and server keep running.

---

### KI-078 — ONNX Runtime aborts while the app exits
**Status:** Open — cosmetic since KI-077, but it is the "Zynkbot stopped" dialog a tester sees after closing the app.
**Affected:** Android, when the process actually exits (swipe away from Recents, force stop, the pre-KI-077 Back).
**Description:** On exit, C runtime teardown runs `libonnxruntime.so`'s destructors, one of which locks a mutex it has already destroyed; bionic aborts the process (`FORTIFY: pthread_mutex_lock called on a destroyed mutex`). Tombstone from the OnePlus, 2026-10-01: `exit` → `__cxa_finalize` → `libonnxruntime.so` → `abort`. The data is already saved by then; the only effect is the crash dialog and a crash entry.
**Fix:** release the ONNX sessions (wake-word model, verifier) before the runtime exits, or stop the process with `_exit` once the app's own shutdown is done so no destructors run. Not part of the sync rebuild.

---

### KI-079 — A photo or screenshot cannot be sent on its own
**Status:** Open (Matt, 2026-10-01).
**Affected:** Both phones, desktop too.
**Description:** Attaching a picture does not enable Send; some text has to be typed first. Asked for a screenshot, the user has to type "here it is" to send it.
**Fix:** enable Send when there is an attachment and no text; send the attachment with an empty message.

---

### KI-080 — Every start of the sync service added another sync loop (fixed)
**Status:** Fixed 2026-10-02 (`509f815`).
**Affected:** Every device, every build before the fix.
**Description:** `start_auto_sync` was called at startup, from the Sync panel's "Sync now", and when a peer sent a resume notice; each call spawned a new 60-second loop and none ended. On 2026-10-02 the desktop was running seven loops and the Pixel about fifteen — fifteen full sync cycles a minute, each one building a 300-row slice for the closed laptop and failing to connect. Found while looking at the Pixel's battery (Zynkbot: 27 mAh since the last charge, so not the cause of the charging problem, but wasted CPU all the same).
**Fix:** one loop per service, guarded by a flag; a slow cycle no longer bursts catch-up checks; a peer that refused a connection in the last two minutes and sends no heartbeat is skipped.

---

### KI-085 — A thread deleted on one device came back if another device still had it open (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-06 (migration 0019, b26). Threads now have tombstones like memories: the local delete and an incoming delete both record the thread in `deleted_sessions`; an incoming thread or message for a tombstoned thread is ignored; saving a reply into one is refused. The screen is told which threads a sync deleted (`zynksync-threads-changed`): an open thread closes with the notice "This conversation was deleted on another device, so it was closed here", and the History list refreshes by itself.
**Affected:** Every build up to `1ea4453`.
**Description:** Raised by Matt during test D13: a thread deleted on the Pixel while open on the laptop. The deletion did reach the laptop's database, but the screen was never told, and saving the next reply recreated the thread row (the exchange logger creates the thread if it is missing), which synced back out with only the new messages on every device.

### KI-086 — History: tapping the rename pencil a second time restarted the edit instead of saving (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-06. While a title is being edited, the pencil saves (its hint reads "Save name"); Enter still saves and Escape cancels.
**Description:** On a phone, tapping the pencil again blurred the text box (which saved) and then reopened the edit with the stale old title, so the name looked like it had reverted until a third tap and Enter. Reported by Matt on the OnePlus during test D14.

### KI-084 — Rows written during a first-contact full send could be skipped for good (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-06 (b25). The full send now remembers where the queue stood when it began and sets the peer's cursor there, so the queue carries everything written during the send.
**Affected:** Builds `509f815` through `16e16b9`, any device pair during their first contact (or a peer so far behind that it gets the live tables), which on real data takes many minutes.
**Description:** A first contact sends the live tables in 300-row slices, one per cycle, walking sessions, memories, messages and links in turn. A row written while the send is running lands behind the offset if its section has already been passed, so the slices never reach it; and the cursor set at the end pointed to the queue's end *at that moment*, so the queue path skipped its row too. Found in test D11 on 2026-10-06: two messages written on the laptop at 14:26, during a 26-minute first contact with the OnePlus, were missing on the OnePlus while the six written after the send had arrived.
**Fix:** `FULL_SEND_OFFSET` keeps `(offset, through)`; `through` is taken at the first slice and reused for the cursor. Harness b25 writes a thread between the first and second slice and checks it arrives; it fails on the previous code.

### KI-087 — OnePlus (ColorOS): the app is frozen or killed a few hours after leaving the screen, and sync stops (mitigated)
**Status:** Mitigated on `sync-rebuild` 2026-10-07: from its second start the app asks once for the battery-optimization exemption (the system "let app always run in background" dialog). Fallback if testers still see it: a foreground service for sync.
**Affected:** Android, worst on OnePlus/ColorOS; the Pixel showed the same whenever its screen was off for long.
**Description:** 2026-10-07: the OnePlus app logged nothing from 07:55 to 10:21 UTC, its sync port was closed and neither the desktop nor the laptop could reach it, although the phone itself was awake. Bringing Zynkbot to the front started the app afresh (`[Startup]` lines), so the OS had killed it. Nothing is lost — the queue delivers everything when the app returns — but a phone that is "on" is not necessarily syncing. The test protocol says to open Zynkbot on the OnePlus before a test where it should receive.

### KI-089 — A device whose address keeps changing received nothing for hours, although it called in every minute (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-07 (b28): any verified request from a peer clears our "silent peer" mark for it, so the pull it is making is served (and its address is corrected from the same request, as before).
**Affected:** Every build from `509f815` to `119a0ca`; any device whose address changes often. The Pixel on GrapheneOS changed address seven times in two days, on nearly every Wi-Fi reconnect.
**Description:** After a connection to a peer fails, the sender skips that peer for two minutes unless a heartbeat arrives (the closed-laptop fix, 2026-10-02), and every further failure re-stamps the two minutes. When the Pixel moved, our pushes to its old address failed every cycle, so the mark never expired; and the same skip applied inside the pull the Pixel itself was making, so the pull returned nothing. The Pixel's requests still reached us (its last-seen time stayed fresh), which hid the fault. Found in test G27: a memory made on the OnePlus at 16:45 UTC never reached the Pixel, whose pull cursors on the OnePlus and the desktop had not moved since 16:19 and 15:21.
**Design note:** a pull is still served by pushing back to the caller's recorded address. Returning the batch in the pull response itself would make a device that can call out but cannot be called (changing address, firewall, hotspot) a full participant; proposed to Matt 2026-10-07. **Done 2026-12-04 (KI-115):** the batch comes back in the pull reply.

### KI-090 — A dictated comma after "remember" hid the Remember command (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-07 with a unit test: "remember, colon …" and "remember. colon …" are the command.
**Description:** The spoken form required whitespace right after "remember". Dictation often writes "remember, colon the ferry runs hourly in summer", which therefore went to the model as chat; the extractor stored its paraphrase ("User noted that the ferry runs hourly in summer") instead of the words said. Found by Matt during the sync pass, comparing memories made by voice with ones typed.

### KI-094 — Memories deleted after a cloud backup came back from a restore and spread to every device (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-14 (migration 0020; harness b29–b31; restore unit test). Found by Matt in test J39 of the sync pass, 2026-10-08: the laptop's restore revived "favorite color is orange" and "elite Clash of Clans player", both deleted days before, and they synced to the desktop and both phones.
**Description:** Three holes. (1) The restore only skipped memories whose text was already present and then *cleared* the local tombstones of what it restored, so a deletion made after the backup was undone. (2) A deletion traveled by the row's `sync_id` only; copies that predate migration 0013 were named independently on each device, so the desktop's delete missed the OnePlus's copy of the same text, and the backup taken from the OnePlus still held it. (3) A device joining by first contact received live rows only, never the deletions, so a re-paired laptop with 121 tombstones to the desktop's 131 had nothing to refuse the revived rows with.
**Fix:** Deletions win (Matt, 2026-10-14, reversing the 10-08 call): a restore brings back the backup minus anything deleted since it was taken, says how many stayed deleted, and gives restored rows the backup's time rather than now, so a peer's later deletion outranks them. A deletion carries sha256(content) and the moment it happened, and the receiver removes any copy of that text not changed after that moment, whatever it is named. The deletions a device already holds are queued once more by hash (0020), and on its first start after the change a device forgets how far it has heard from each peer so every peer starts it over and its stray copies are swept with the new code in place (0021; the desktop's re-send reached the laptop and the Pixel while they still ran the old build). When two devices know a deletion at different times the earlier one is kept, because old builds stamped a received deletion with the moment it was applied. A first contact sends the deletions with its first slice. A memory made again after its deletion, with the same text, is a new memory and does restore. Undo-delete and choosing among several backups are roadmap items.

---

### KI-097 — Turning Hey Zynk off and on while its models were loading killed the listener (fixed)
**Status:** Fixed on `beta5` 2026-10-20. Found in the Pixel's log on the first beta5 build: Matt flipped the toggle off and on, the log showed "Speech gate loaded" and then "Failed to load ONNX models: null", and the service quit.
**Description:** `loadAndStart()` built the ONNX sessions on its own thread and wrote them straight into the service's fields. `stop()` (the toggle going off, or a restart superseding this one) closed and nulled those same fields. When the stop landed while the loader was still working, the loader's next use of a field it had just set threw a NullPointerException (the "null" message), the catch block called `stopSelf()`, and nothing listened. The new speech-gate load lengthened the window, which is why beta5 showed it on the first try; the race existed before.
**Fix:** The sessions are built into locals and installed under a lock at the end, and `stop()` bumps a generation counter under the same lock. A load that finishes after a stop sees the counter change, closes what it loaded, logs "Model load abandoned", and goes quietly; the next start loads again. The ONNX environment is no longer closed on stop (it is a process-wide singleton the verifier trainer also uses). The failure log now names the exception class.
**Second round (same day, build 23c0737):** the first fix opened a sibling hole. The page sends three start requests within a second of the toggle going on, so two loader threads ran at once; the second finished after the first had installed its sessions and the audio loop was using them, and replaced them, closing the first set under the loop. GrapheneOS's hardened allocator caught the native write-after-free at 12:21:33 and killed the process. Fixed: a load that finds the same models already installed discards its own. Two more findings from the same log: a `stop()` during a pause for another recording left the models unloaded, and the later resume returned silently at its "no models" check, so the listener stayed off until the toggle was flipped (now the resume reloads them); and a screen-off dictation that closed after the 6 s no-speech rule now logs how many Vosk callbacks arrived, with and without text, because at 12:22:25 a spoken alarm request came back as an empty transcript and the log could not say whether any audio reached the recogniser.
### KI-116 — The barcode scanner closed on two real packages and no product followed (Pixel, 2026-12-06; open, cause not found)
**Status:** Open. Changes built on `v1` 2026-12-06 that may or may not cure it; Matt's check on the phone decides.  
**Affected:** The Diet snap-in's "Scan a barcode" on Android, first build (d555bc7).  
**Seen:** Matt scanned four packages on the Pixel 10 Pro XL, two not food and two food (a can of mixed nuts, a jar of snack mix). He reported the scanner "is not working" and typed a number by hand 25 seconds after the last scan. The phone's log shows the scanner opening the camera at 640 by 480 and closing itself about two seconds later, which is what it does when it has read a number.  
**Checked and ruled out:** both products are at Open Food Facts and the app reads their answers (unit test with both). The decoder reads both barcodes from Matt's own photo of them at every size tried, down to 480 pixels, and gave no false reading on 300 pieces of that photo without a whole barcode. A barcode the service does not have was shown as "an error (404)", which is what the two non-food scans would have said; that is fixed (KI-122).  
**Not known:** what the screen said after the two food scans. The screenshots did not arrive, and the app wrote nothing to its log about a scan.  
**Changed 2026-12-06:** a number is accepted only when two frames running read the same one; frames are asked for at 1280 by 720; the card shows the number read, so it can be held against the package; the scanner and the lookup each write a line to the log (how many digits, found or not, never the number).

### KI-117 — A barcode number typed into the Food log's add box was logged as a food (fixed on `v1` 2026-12-06; Matt's check pending)
**Seen:** Matt, walkthrough step 8: the number from a can, typed into the box at the top, became an entry named after part of the number with no numbers. The walkthrough had meant the "Look up online" box inside an entry.  
**Fix:** 8 to 14 digits in the add box, spaces and dashes aside, are a barcode: with the lookup on it is looked up and shown like a scanned one, with it off a notice says what to check. `diet_log` refuses a barcode. Window test and `barcode_in("0 29000 02077 1")`.

### KI-118 — "Forget my numbers for this food" left the entry as it was (fixed on `v1` 2026-12-06; Matt's check pending)
**Seen:** Matt, step 7. The correction was forgotten for the next log of the food; the entry he pressed it on kept the typed numbers, and nothing on the screen changed.  
**Fix:** `diet::forget_own_on_entry`: that entry is worked out from the food table again and the list reloads. Test: steps 6 and 7 through the database.

### KI-119 — By voice the phone said only the model's first sentence about the food log (fixed on `v1` 2026-12-06; Matt's check pending)
**Seen:** Matt, step 2: "The reply I got was garbled. It sounded like 'of your lunch'. It worked in the background." The thread held the whole reply ("Logged your lunch." and the app's line with each food and the day so far).  
**Cause:** `NativeVoiceAnswerer` ends the spoken part at the first `[kit:` line (2026-11-27), and everything the app adds comes after it. Second, not confirmed: the phone was playing through a Bluetooth speaker, which swallows the start of a sound after a silence, so "Logged" may have been lost.  
**Fix:** the app sends its summary in a form for the ear as a `reply-note` event (`diet::logged_spoken`, `changed_spoken`, `spoken_day`) and the phone says it after the model's sentence. A 0.4 s silence goes ahead of the first sentence when a Bluetooth output is connected.

### KI-120 — "My son ate three hot dogs" said to the phone got no answer (fixed on `v1` 2026-12-06; Matt's check pending)
**Seen:** Matt, step 9: "it just responded, no query". Heard hands-free, a statement is answered NO_QUERY by the model, which is silence by design (television).  
**Fix:** with Diet on, NO_QUERY to a message that is someone else's food (`diet::someone_elses_food`: another person, an eating word, and a food the table is sure of) is replaced by "Not logged: the food log counts only what you eat yourself." "She had a great time" stays unanswered.

### KI-121 — Said to the phone, "we're out of chicken" was not caught by the app's own check (found reading the code 2026-12-06; fixed on `v1`; Matt's check pending)
**Cause:** on the voice path the message carries the hands-free preface after the words, and `chat.rs` gave that whole text to `kits::add_missed_out_of`, `diet::intent_of`, `diet::missed_removals` and `kits::apply_actions`. The thing they were "out of" became "chicken [hands-free voice input ...", which is too long to be an item. Typed messages and the bench were not affected, which is why e8a5b45 measured 6 of 6.  
**Fix:** those four read `query`, the person's words alone.

### KI-165 — The kitchen called everything on the grocery list "out", including what he still had (Matt, Pixel, 2026-12-09, from a screenshot; fixed the same day, seen working in a test copy of the desktop app, not yet seen on a phone)

Matt's screenshot: asked about garlic powder, which he has, Zynkbot said it was "currently on your grocery list as out". Then "I have peanut butter, but add it to the grocery list anyway because I'm running low." was answered "Added peanut butter to your grocery list.", after which the kitchen counted the peanut butter as gone as well.

**Cause:** the Kitchen kit is told what is in the kitchen and what is not, and it read every needed item of the Grocery list as out of the kitchen. Being on the list had one meaning.

**Fix (2026-12-09; `kits::add_grocery`, `says_left`, `low_on`, the `low` tag).** A needed grocery item is marked as running low when there is still some of it: the message that put it on the list said so ("running low on", "almost out of", "I have it but add it anyway", "not much left"), or the message said nothing either way about a thing the kitchen holds (checked on the Kitchen kit's cupboard, fridge or spice list, counted in its freezer, or bought in the last two weeks). "We're out of eggs", "the milk went bad" and "we don't have any rice" say it is gone. A thing already on the list keeps its mark when a later message says nothing about it. Bought, or taken off the list, the mark goes. The Grocery list shows "running low" beside such an item. The kitchen is told by naming it among what the kitchen holds: "In the kitchen now (bought in the last two weeks): bread, eggs, Peanut butter (running low)."

**Measured on the phone's model** (`labs/reply_bench/cases_kitchen.json`, k19 to k22, three runs each). A first wording, a line of its own ("Running low, still some in the kitchen (on the grocery list now): Peanut butter."), failed: the model still answered "No, you don't have peanut butter. You need to buy it." and "No, the garlic powder is out." Named in the "In the kitchen now" line, the four new cases pass 3 of 3, the one with Grocery, Kitchen and Diet on included. The whole kitchen set stands at 20 of 22 cases. The two that fail one run of three each (k01, k16) have no low item, so their prompts are as they were, and k16 failed before this change too.

**Tried on screen (2026-12-09, a test copy of the desktop app on its own data folder, a cloud model, the To-do, Grocery, Kitchen and Scanner kits and the Diet snap-in on).** His sentence was answered "Added peanut butter to your grocery list", the Grocery list showed "Peanut butter · running low", and "Do I have peanut butter?" was answered that he has it, is running low, and that it is already on the list. "We're out of eggs" put eggs on the list with no mark, and "Do I have eggs?" was answered that he is out. Not tried on screen: a plain "add garlic powder to the grocery list" for a thing the kitchen holds, which the test copy's kitchen did not hold; that case is covered by a test of the code only.

**Between builds:** the mark travels with the item to the other devices. A build from before this ignores it and reads the item as out, as it always did.

### KI-169 — A problem report with the conversation included carried the whole thread, and memory titles and snippets from the log (Matt, from a report made on the Pixel, 2026-12-09; fixed the same day, not yet seen on a device)

Matt, after making a report on the phone: "I didn't realize how long that report was." Two things were in it that nobody had meant to send.

1. **The whole thread.** The box says "include the current conversation", and the page handed over every message of it. A thread kept going for a day is a long and personal document.
2. **What the log says of memories.** The last 300 log lines hold, for each question, the titles of the memories recalled for it, a snippet of each one used, and the reason a model gave for linking two. With the box unchecked those lines were blanked (`app_log::scrub_user_text`, since 2026-09-09). With it checked nothing in the log was blanked at all, on the reasoning that the person had chosen to share the conversation. But the memories recalled for a question are not the conversation, and a person who checks the box has not been told they go too.

**Fixed (2026-12-09).** The box adds the last ten exchanges (`utils/reportThread.js`), with a first line saying how many came before. `app_log::scrub_memory_text` is applied to the log lines of every report, ticked or not: recalled titles and snippets, linking reasons, a fact the extractor dropped, the map's busiest titles and the explanation typed when two memories are kept. With the box unticked, the words searched for on the web and the addresses of pages fetched are blanked as well; a test written for those caught that a search server's own address in the line had stopped the rule from matching. The report can be saved as a file (a computer) or handed to the share sheet (a phone), so it need not be pasted anywhere whole. The guide's section 10 says what a report holds.

### KI-168 — "Share folder" was read as one folder that two people both hold (Matt's parents, 2026-12-08, told 2026-12-09; renamed the same day, not yet seen on a device)

Matt: "They ran into a huge amount of confusion because in Zincbot's instructions and explanations, I use the term share folder. They didn't know what that means, and it is a technical term ... they assume a share folder was a folder that they were both sharing, not that each of them was sharing with each other. Caused a lot of confusion and 15 minutes to straighten out."

The words describe the mechanism from the inside. What a person sees is two separate folders, one on each device, and each device looking into the other's.

**Changed (2026-12-09; `utils/shareNames.js`).** A folder is named by whose files are in it. This device's is "Files from this device", on a phone with "(files you download go here too)", which is true there and not on a computer, where a saved file goes wherever the person picks. A linked device's is "Files from" its name: "Files from Dad's phone". "Share a Directory", "Unshare", "Shared With Me" and "My shared folder" are gone from the pages, and the guides say the same. The code and its comments keep the old word, which nobody using the app reads.

### KI-159 — "Send anyway?" on a file too long for the model: Yes sent a file the model could not read whole, and No left the app waiting (found reading the code 2026-12-09; fixed the same day by removing the question, not yet seen on a device)

Seen while the KI-137 change was read through, not in use. With a text file attached that is larger than the model can read, the app asks "Send anyway?". By then `handleSendMessage` in `App.jsx` has already switched the page to waiting and emptied the message box; on No it returns without undoing either. The page then shows a reply under way that never comes, the send button stays off, and the typed question is gone, until the app is restarted. The attached file stays.

**Proposed first:** on No, end the waiting state and put the typed text back in the box.

**Fixed another way (2026-12-09).** Matt: "You can get rid of the send anyway message if it doesn't do anything. There should be an error if a file is too long, right?" It did do something: Yes sent the file anyway, and the reply then failed or ignored the end of it, which is not worth a question. The question is gone. The size is checked before the page starts waiting and before the box is emptied, and a file too long is refused with a sentence: about how many words it holds, about how many the chosen model can read in one message, that nothing was sent, and that a long document belongs in the Knowledge Base (`utils/fileTooLong.js`, six tests).

### KI-158 — "Hey Zynk" got worse: the voice profile stops learning, and the phone files its owner's own wakes as "not the owner" (tester Mike on beta 2, and Matt on the Pixel, reported 2026-12-09; fixed in code the same day on Matt's go and measured on the OnePlus's clips; the comparison on the phones themselves is under way)

Mike, after moving to beta 2: in the van "it didn't work near as good as it used to. I retrained it while driving this morning and it still didn't work very good. I am getting a lot of 'No query' responses which never used to happen." Matt the same day: "mine is firing quite frequently, and I'm having to hit, yes, that was me, more than it seems like I used to. It almost seems like the training isn't working."

Nothing in the detector changed between beta 1 and now: the threshold, the two-in-a-row rule and strict mode (off) are as they were. What changed is what the phone teaches itself from, and three rules in `WakeVerifierTrainer.kt` and `WakeWordService.kt` work against the owner.

1. **A new profile is measured against a number from an easier day, so it is never accepted.** `trainIfDue` promotes a candidate only if its held-out rates are no worse than the rates "recorded when the current profile was promoted" (rule of 2026-10-20). The profile in use is never measured again. Every clip added since, above all the ones the owner vouched for with "Yes, that was me" (since 2026-12-06), which are by definition the ones the profile got wrong, makes today's test harder than the one the old number came from, and the sum of the two rates had no tolerance at all (`keepNew + stopNew < keepOld + stopOld`), so a candidate one clip lower on either rate lost. (An earlier wording here said "a tie loses"; an exact tie passed.) Seen on the OnePlus: 26 candidates trained between 4 December 23:41 and 5 December 12:01, 26 turned down ("keeps 97% ... profile in use had 98% and 97%"), the profile in use unchanged since 3 December. So the taps on "Yes, that was me" are kept and teach nothing. The Pixel is a release build and its log cannot be read, so a running copy of its wake lines is kept from 2026-12-09, and within minutes it showed the same there: "Candidate profile from 60 real clips not promoted (held out: keeps 90% of own wakes, stops 93% of negatives; profile in use had 85% and 95%)". A profile five points better at hearing its owner was turned down for being two points worse at stopping others, against numbers from the day the old one was accepted: either rate more than one point down blocks a candidate, whatever the other gained.
2. **A wake the profile accepted is filed "not the owner" whenever the turn after it came to nothing, whatever its score.** `labelLastClip(false)` runs for nothing heard and for a question the model judged not a request (NO_QUERY), and has no score test, while filing a clip as the owner's needs 0.80. In a loud vehicle the transcript of a real question is poor, the model answers NO_QUERY, and the owner's own "Hey Zynk", accepted at any score, becomes a negative. Since beta 2 (2026-11-28, KI-112) ten new negatives start a retrain, where before only five new real clips did, so the damage now arrives the same day. This is the likeliest cause of Mike's report: more NO_QUERY in the van, each one teaching the phone to reject him there.
3. **In beta 2 only: a freshly taught profile files its owner's low scores as negatives.** A rejection under 0.15 was labelled false on the spot on any profile. A profile from 20 clips is that wrong about its owner (the Pixel, 2026-12-06: 0.13 and 0.06 for Matt himself). Fixed after beta 2 on 2026-12-06 (a profile from fewer than 40 clips is not believed), so beta 3 carries it; Mike's two re-teachings, one of them while driving, each made such a profile.

4. **A profile that has heard 40 of its owner's clips is believed when it is sure, and it can be sure and wrong.** A rejection under 0.15 on such a profile shows no card and is filed "not the owner" on the spot (KI-112's rule for the OnePlus's television). The Pixel, 2026-12-09, three detections in three minutes at detector scores 0.9998, 0.979 and 0.999: the profile gave 0.138, 0.025 and 0.384. The first two were dropped with no card and filed as negatives; only the third asked "Was that you?". Whether those were Matt is his to say; if they were, his own voice is going into the negatives on a phone whose files cannot be reached to take it out again. It also turns rule 1 into a trap: a candidate that rightly accepts those clips "fails to stop" them, so its stop rate looks worse and it is turned down. And it means rule 1 cannot be fixed alone: while nothing is promoted the wrong labels do no harm, and the day promotion works they start to.

Also seen: a "Was that you?" card nobody answers files a sure rejection as false, and a driver cannot tap a card; and on the OnePlus the negatives have no cap (3,648 false clips against 62 real), so each retrain there fits some 18,000 rows six times over, 26 times in fourteen hours, which is battery spent for nothing while rule 1 turns every result down.

**The Pixel on the day of the report, before the fix (its wake lines from 11:18 to 12:46, scores and reasons only).** 44 detections. Ten came while the phone's own speaker was playing, and the profile stopped all ten (highest score 0.255), which is right. Of the 34 with the speaker silent it accepted 7, at 0.568 to 0.825, only one of them at the 0.80 a wake needs to be kept as the owner's. It rejected 27: 16 under 0.15, shown no card and filed "not the owner" on the spot; 2 between 0.15 and 0.20; 9 in the band that asks, for 8 cards, none answered Yes. Eight times a detection followed another within 20 seconds, which is what a person saying it again looks like: 0.033 then 0.725 three seconds later, 0.024 then 0.637, 0.004 then 0.721, and at 12:28 three in ten seconds at 0.041, 0.377 and 0.367, all turned away. Whose voice each was cannot be read from a score, and Matt cannot say either. Three newly taught profiles in those ninety minutes (keeps 90%, 88% and 90% of his wakes) were each turned down against the 85% and 95% on record.

**Fixed 2026-12-09 (Matt: "Do the wake word fixes and then compare the old and new files and make sure it's working better").** Two of the four proposals changed once they were tried on the OnePlus's own clips, and this is what was built (`WakeVerifierTrainer.kt`, `WakeWordService.kt`, `WakeVerifier.kt`; ten Kotlin tests on the trainer, four of them new):
- **Rule 1, which profile is in use.** A newly taught profile takes the place of the one in use when it is a working profile by its own held-out test: it keeps 84.5% of the owner's wakes and stops 90% of the negatives, the bar a profile already needed to be switched on (`replacesProfileInUse`). Nothing is compared with what the old profile scored on the day it was promoted. The proposal was to measure the old profile again on today's clips; that was dropped, because a profile scores best on the very clips it was taught from, so it would have won that comparison every time and frozen the phone the same way.
- **Rule 2, a turn that came to nothing.** A wake the profile scored 0.80 or more is not filed "not the owner" because the turn was empty; it is left out (`emptyTurnFilesFalse`). A label the same turn already earned stays, so a tap on the Z to stop a spoken answer no longer turns an answered wake into a negative, which it could. Lower accepted scores are filed as before and go through the second look.
- **Rules 3 and 4, the phone's own guesses: a second look.** The proposal was not to file a detection the detector itself is very sure of. That cannot work: on the OnePlus the detector is as sure of the television as of its owner (0.99 or more for 53 of 62 real clips and for 2,020 of 3,648 false ones). Instead every "not the owner" label now says why it was written (`false said` for the owner's own No on "Was that you?", `false auto`, `false empty`, `false silence`), and only the owner's No is taken at its word. Before every training a second profile is fitted from the owner's clips against the built-in negatives and those No clips, never the guesses, and a guess that profile takes for the owner loses its label and teaches nothing (`secondLook`). This runs at every training, so the labels already on a phone are looked at again too, not once but each time, as the owner's set grows.
- **A cap.** The newest 2,000 "not the owner" clips are kept and only the newest 300 keep their noisy copies (`MAX_FALSE_CLIPS`, `FALSE_CLIPS_WITH_COPIES`); 25 new ones start a training, not 10.
- **Old against new on the same wakes.** `BAR_VERSION = 2` makes every phone teach itself again once under these rules. The profile the old rules left in use is kept once as `hey_zynk_verifier.before.json`; it blocks nothing, and every detection is logged with its score beside the new one (`verifier=0.912 old=0.340/0.50`, the last number being the old profile's own line).

**Measured before any phone got it** (`labs/wake_verifier/replay.py`, the phone's trainer on the desktop, on the OnePlus's 62 real and 3,648 false clips of 26 November to 5 December; for 263 logged detections it gives the score the phone itself logged to within 0.0005):

| What was tried | Without the fix | With it |
|---|---|---|
| Ten of the owner's wakes planted among the negatives (20 tries): taken back out | 0 of 10 | 9.0 of 10 |
| The same: the owner's held-out wakes kept | 92% | 95% |
| The same, planted as said over road noise: taken back out | 0 of 10 | 9.5 of 10 |
| The same tries: later false triggers let through, of 600 | 22.6 | 29.3 |
| Replay from the phone's own profile of 3 December, the 1,361 clips after it: newly taught profiles that came into use | 0 of 135 | 54 of 54 |
| The same replay: false triggers let through, of 1,345 | 39 | 49 |
| Replay of all ten days from the first profile on, each clip judged by the profile in use when it arrived: the owner's wakes kept | 37 of 42 | 41 of 42 |
| The same replay: false triggers let through, of 3,648 | 110 | 132 |
| The same replay: profiles taught, and how many came into use | 366 and 71 | 147 and 139 |

What this shows and what it cannot. The fix does what it is for: a clip of the owner's that was wrongly filed comes back out nine times in ten, and new profiles come into use. Over the ten days replayed the phone would have kept 41 of its owner's 42 wakes where the old rules kept 37. It costs between one more false trigger in 200 and one more in 100 getting through (3.0% to 3.6% over the ten days), because the room's sounds most like the owner are no longer learned (3 or 4 in 100 of the room's clips are left out; 185 over the ten days). It cannot show the owner's rejected wakes getting better, because the OnePlus never kept one: a wake it rejected was filed as a negative or not at all, so the 16 real clips after 3 December are by construction the ones its profile accepted. That is what the comparison on the phones is for. Tried and not built: keeping the "nearest misses" among older negatives stopped more of the television (35 of 1,345 let through) and lost one of the owner's 16; keeping only the newest 600 let 59 through; noisy copies for all 2,000 changed nothing (50 against 49).

**Still to see on the phones:** the first training after the install (how many guesses the second look takes back, and whether the new profile comes into use); then ten known wakes by Matt on the Pixel, read from the wake lines as old score against new; then a day of ordinary use on the Pixel and the OnePlus's television room. Until those are in, "working better" is measured on saved clips only.

**Wanted from Mike:** right after a bad drive, Report a problem with the "Hey Zynk" box checked. The report carries the last 200 wake lines, scores and reasons with the spoken text left out, which shows which of the rules it is on his phone. He is on beta 2, which has none of this; a beta carrying only the wake word changes is Matt's to call once the phones here show it working.

**10 December, the day of ordinary use (test 148): the television was answered once.** By 9 AM the Pixel had heard 39 wakes, turned 36 away and answered 3. One of the three, at 8:23, was the television: the voice check gave it 0.69, where anything over 0.50 is answered, and the profile in use before 9 December would have given 0.16. Matt stopped the answer with a tap. At 8:17 another sound scored 0.59 (0.52 on the old profile); the phone listened for 30 seconds and the model rightly judged the words not meant for it. Counted against the new profile; no change made until the day is in.

### KI-167 — Cancel while a passphrase's key is being made does not stop it (found reading the code 2026-12-09, with "Suggest one"; open, small)

Set Passphrase asks the backend for the key (`derive_key_from_passphrase`), which sets it as the device's key when it is made. Cancel, the ✕ or Back pressed while the window says "Deriving key…" close the window and stop nothing: the key is set a moment later, and nothing says so. It was always so. It matters a little more now that the passphrase can be five suggested words a person has not yet written down, and with Zynk Backup, where the request goes through the service and can take longer.

**As far as it is handled:** words that were on show when Set Passphrase was pressed are kept if the window is closed meanwhile, and shown the next time the passphrase part is opened in the same run of the app (`MemoryManagerModal.jsx`, `handleSetPassphrase`). A restart loses them.

**Fix, not built:** make Cancel, the ✕ and Back wait while a key is being made, or say on the Memory Manager's message line that the passphrase was set.

### KI-157 — Backup: a saved encryption key cannot be typed back into a new device (found reading the code for Matt's passphrase question, 2026-12-09; fixed the same day on Matt's go, not yet seen on a device)

The "Save your backup key" window shows the 64-character key with Copy Key and says to store it. A key reaches a device in two ways only: by sync from a paired device, or made from a passphrase typed there. No box takes the long key. So a person who stored the long key and then lost every device has the key and no way to give it to a new install; only a passphrase, set beforehand, opens the backup there.

**Done for now:** the setup steps and the key window lead with the passphrase and say how it is used (see the changelog, 2026-12-09), and the networking document says the long key cannot be typed in yet.  
**Fix (2026-12-09):** a third choice in that window, "I have a saved key", with a box that takes the 64 characters, checks them, and makes them this device's key (`use_saved_backup_key`). Spaces, line breaks, dashes and capitals are forgiven. The key it replaces is kept once as `backup.key.previous` in the data folder, and the same is now done when a passphrase replaces a key.

### KI-156 — Diet: a restaurant's fish and chips was counted as a handful of potato chips (Matt, Pixel, 2026-12-09; fixed the same day for cloud models; with a model on the device a part-match is no longer kept, also 2026-12-09; neither seen on a device yet)

Matt: "It tried to say that my entire Applebee's fish and chips meal was 179 calories, and I had to correct it. On the other hand, once I asked the Claude model to estimate it, it came back great ... I almost wonder if we should have the cloud model estimate everything instead of trying to use these tables."

**Cause:** the table has no row for the meal, and `diet::lookup` takes a common name it finds inside what was said for the food. For "fish and chips", with or without the restaurant's name, the name is "chips" and the row is "Snacks, potato chips, plain, salted", one ounce. (Until the evening of 2026-12-09 this entry blamed the lookup's last step, the row sharing the most words. Counting by step showed that step made 2 of the 48 guesses measured below and the common name inside a longer dish made 38.) The same step makes "chicken alfredo" plain roast chicken and "chicken tenders platter" one frozen tender of 21 grams. The entry is marked as a guess, but it is said and totalled as a number.

**Measured 2026-12-09** (`menu_bench` in `diet.rs`, an ignored test; data and results kept outside the repository). 55 menu items drawn at random, five from each of eleven restaurant chains, each with the calories the chain publishes; the table and three cloud models were given the item's name with the chain's, the models through the app's own estimate question, three runs each.

| Who | Answered | Median error in calories | Within 20% | Off by half or more |
|---|---|---|---|---|
| The food table | 48 of 55 | 71% | 5 of 48 | 35 of 48 |
| Claude | 55 of 55 | 18% | 30 of 55 | 8 of 55 |
| GPT | 55 of 55 | 5% | 42 of 55 | 4 of 55 |
| DeepSeek | 55 of 55 | 14% | 32 of 55 | 9 of 55 |

On 20 plain foods with an amount (2 eggs, 6 oz chicken thigh, 1 cup rice), where the table is the reference, the three models' median difference from it was 0 to 1%, with 16 to 19 of 20 within 20%. Two cautions: these are famous chains, and GPT gave many of their numbers to the calorie, which is recall and not estimating, so a local restaurant would do worse than this table shows; and the published numbers are the copies a nutrition site keeps, some dated 2021.

**What it says:** for a restaurant meal the table's guess is wrong nearly every time and a cloud model is close most of the time; for plain foods the table is exact, free, the same every time, and needs no network. **Fix (2026-12-09, Matt: "First the table and then a call for anything that it doesn't immediately have information for"):** an entry the table is not sure of (a guess, or no numbers) is estimated by the cloud model being talked to, before the reply is composed, and entered as an estimate that names the model and what it assumed (`commands::kits::estimate_unsure`, `diet::apply_estimate`). Tried live: the fish and chips went from 149 kcal to about 1,300.  
**With a model on the device (2026-12-09, Matt: "go ahead and build the fix so the phone's own model logs empty numbers. Can you have a pop-up saying that it's logged with empty numbers and needs to be filled out?").** Nothing is sent, and a guess that answers for only part of what was said is no longer kept either: the entry is logged with no numbers (`diet::clear_guess`, called by `estimate_unsure` when there is nobody to ask). The table now records how it came by a row (`diet::How`), and two ways are part-matches: a common name that is only part of the dish ("fish and chips" as potato chips, "grilled salmon rice bowl" as plain salmon, "chicken alfredo" as roast chicken), and the row that merely shares the most words. The reply says so, written and spoken alike: "Logged 1 Applebee's fish and chips with no numbers. Tap it in the food log to fill them in." With other foods in the same message the list reads "(no numbers)" for it and the reply adds "Tap "Applebee's fish and chips" in the food log to fill its numbers in." The Food log shows "no numbers yet" on the entry and, above the list, that the day's totals leave it out until it is filled in. It is said in the reply, so that it is heard when the answer is spoken, and marked in the log; it is not a pop-up.

What keeps its numbers: everything the table is sure of (all 20 plain foods in the measurement); a made dish the table has by its name, counted as a typical recipe and marked "Check this" as before ("a bowl of chili", "a turkey sandwich", "chicken noodle soup", and a dish said with one more word, such as "turkey chili"); a row that has every word said; and the person's own numbers for a food, which are also never put to a cloud model now (`diet::own_numbers`; until this they were, when the amount was one the app could not scale). On the 55 measured dishes 48 were guesses: 40 are part-matches and lose their numbers (3 of the 40 were within 20% of the published calories, 30 were off by half or more, 36 were more than 10% too low), and 8 keep a typical dish's number. The lookup itself is unchanged, so with a cloud model whose answer fails or comes too late the guess still stands, marked "Check this".

**Still wrong, seen in the same measurement and left for now:** of the 8 that keep a number, 5 are dishes of one chain whose name is itself a dish word. "Chili's The Boss Burger" is read as chili, 388 kcal against 1,532 published. A typical dish's number is also low for a restaurant's portion of it (a pizza, 285 against 690).

**Measured again the same afternoon with the models that run on the device (Matt: "see how well Claude versus Sophro, the local model, is able to calculate the macros for a meal").** The same 55 menu items and 20 plain foods, the same estimate question, three runs each; Claude through the cloud call, Sophro (the phone's model) and Gemma-4-12B (a desktop download) from their files.

| Who | Median error in calories | Within 20% | Within 40% | Off by half or more | Its median answer runs | Median error in protein, fat, carbs |
|---|---|---|---|---|---|---|
| Claude | 15% | 31 of 55 | 44 of 55 | 6 of 55 | 3% high | 3 g, 8 g, 13 g |
| Gemma-4-12B | 28% | 21 of 55 | 43 of 55 | 9 of 55 | 17% low | 7 g, 9 g, 19 g |
| Sophro | 40% | 17 of 55 | 28 of 55 | 20 of 55 | 40% low | 15 g, 18 g, 19 g |

Sophro gives a typical-meal number whatever the dish: 46 of its 55 answers were between 300 and 600 kcal, and for the twelve dishes published at 1,000 kcal or more its median answer was 400, where Claude's was 1,140 and Gemma's 840. It was more than 10% low on 44 of 55; a burger published at 1,532 came back 450. On the 20 plain foods the median difference from the table was 0% for Claude (18 of 20 within 20%), 1% for Gemma (16 of 20) and 19% for Sophro (10 of 20, four off by half or more). Every reply could be read. The two local models gave the same number on all three runs for every dish; Claude's three runs agreed on 29 of 55. Claude's line is a second run and differs a little from the morning's. The same run shows what the table's nearest row is on these dishes: "Olive Garden Shrimp Alfredo" matched olives, 5 kcal, against 1,150 published. **What it says:** the phone's own model cannot stand in for a cloud model on a restaurant dish, so the proposal stands as it is: no numbers and the button to ask, in place of a wrong row or a low guess. `docs/BENCHMARKS.md` section 5c has the full table.

### KI-155 — Diet: a made dish with no numbers was answered "I did not pick a product for stuffed cabbage rolls" (Matt, Pixel, by voice, 2026-12-09; fixed on `v1-work` 2026-12-09; Matt's check pending)

The fix of KI-150 worked: two stuffed cabbage rolls were logged with no numbers and not as cabbage. But the voice then said "I did not pick a product for the cabbage rolls." Matt: "What it should say is I don't know the exact macros for that, so you'll have to enter them manually." The sentence is the one for a packaged food with several products online to choose from; the lookup had found a few products sharing the dish's words, so the entry carried a count of choices.

**Fix:** an entry with no numbers that names a made dish (`diet::names_dish`, the dish words of KI-150), or that has no products to choose from, is said as "I do not know the numbers for stuffed cabbage rolls. Enter them in the food log, or ask for an estimate there.", and the written reply says the same with "ask a cloud model for an estimate there". A packaged food with products to choose from keeps "I did not pick a product". Test: the cabbage rolls lines in `said_aloud_is_short_and_someone_elses_food_is_told_from_talk`.

### KI-154 — Kitchen: "add rice and eggs to the kitchen" said nothing of the eggs (Matt, by voice, 2026-12-09, test 137; fixed on `v1-work` 2026-12-09; Matt's check pending)

Matt: "it only added the rice because rice wasn't there, I think. It didn't say anything about adding eggs, and eggs were also already in my refrigerator, so I don't know what it did." It did the right thing and said half of it: rice went to the cupboard, and eggs, already on the Fridge list, were left there. The reply named only what was added: "Noted: rice in your cupboard."

**Fix:** what is already in its place is read before the add (`kits::kitchen_already`) and said after it: "Noted: rice in your cupboard. Already there: eggs in your fridge." With a list named, "Already there: rice." When nothing was added and the kitchen was named, the reply is the "Already there" sentence alone, which says where. The freezer is left out, since it counts. Test: the last lines of `things_added_to_the_kitchen_go_where_they_are_kept`.

### KI-153 — Kitchen: "add chicken thighs to the kitchen" filed them in the cupboard (Matt, by voice, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt: "I'm trying to add chicken thighs by saying, hey Zynk, add chicken thighs to the kitchen, and it's not working." The one attempt on record was heard right and handled by the app, and its reply was "Noted: chicken thighs in your cupboard.": when no shelf is named, the code of KI-131 put every thing on the Cupboard list, so the thighs were in the kitchen but not in the fridge, where one looks for them. Attempts that never reached the app, if there were any, leave no trace and cannot be told from here.

**Fix:** "the kitchen" files each thing where it is kept (`kits::kitchen_place`): the Kitchen kit's own list that offers it by name, else the Grocery kit's section for it (meat, fish, dairy and produce in the fridge; frozen things in the freezer; the rest in the cupboard). The reply names the shelf, several things are grouped by shelf, and a thing already on another shelf's list moves. Tests: the shelves of thirteen things (beside the KI-131 lines in `kits.rs`), and `things_added_to_the_kitchen_go_where_they_are_kept` runs it against a database.

### KI-152 — Scanner: a bag of almonds "didn't work" by its barcode; the same product was found by name (Matt, Pixel, 2026-12-08; open, waiting on one detail)

Matt scanned a bag of flavored almonds and the scan did not log it; typing the name with the maker found it at once. The public database answers for that product's barcode in both its 12-digit and 13-digit forms, with a name and numbers, so the lookup the scanner makes would have found it had that number reached it. Two causes remain: the camera never read the barcode (a glossy, curved bag), or the bag in hand carries a different number than the entry found by name (another size of the same product). The release build's log cannot be read from outside the phone. Asked of Matt: did the scanner say "not found", or did the camera never pick the barcode up?

### KI-151 — A reminder stopped on one phone kept ringing on the other (Matt, two phones, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

"I set an alarm using the reminder and it worked great. But when it went off, I stopped it on one phone, but it kept going off on the other phone. So they need to sync." A task with a time is one row that syncs; each device then sets its own alarm from it and rings by itself, and Stop was a matter for the one device. The sync of rows runs on a cycle of minutes, far too slow for a ring of 30 seconds, so the fix is a message of its own: Stop by hand (the notice, the Stop page, a tap in the app, "Hey Zynk", the desktop's Stop or Dismiss) posts the task's moment and words to every paired device at once (`/api/zynksync/ring-stopped`, the same check of the caller as pause and resume, four seconds at most, all devices in parallel). The receiver finds its own row for that task (`todo::task_at`: the row numbers differ between devices) and stops its ring without sending anything back; if its clock is a little behind and it has not rung yet, the alarm is taken away and the notice shown instead. A ring that ends by its 30-second cap tells nobody. Limits: a device that cannot be reached at that moment rings its 30 seconds out, and a phone whose app has not been opened since it was restarted has no sync service running to send or receive with. Unit tests for the row lookup and for the desktop page's side; the two phones together are Matt's test.

### KI-150 — Diet: "two stuffed cabbage rolls" was counted as raw cabbage, 45 kcal (Matt, Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

The test for the cloud estimate said to log "two stuffed cabbage rolls" and expect the estimate pop-up. No pop-up came, because the food table had not come up empty: it had taken the one word it knew and counted 178 g of raw cabbage. The test was written without running that line through the table first, which was the mistake. The made-dish rule of KI-144 knew a sandwich, a soup and a stew, not a roll or anything stuffed. Fix: "roll" and "stuffed" are dish words that do not stand for a plain kind, so "stuffed cabbage rolls", "stuffed mushrooms", "stuffed peppers" and "lobster roll" are that dish or are not found. Not found, the entry has no numbers and the reply says so; with a cloud model chosen the estimate is offered. "Dinner roll", "egg roll", "kaiser roll" and "stuffed olives" (a new common name) are found as before. Matt's word the same day: the pop-up need not follow him to another screen; a reply that says the numbers are missing or a guess is enough for the first version.

### KI-149 — Diet: an entry with typed numbers kept them when its amount was changed (Matt, Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt logged two slices of keto bread, put the carbs right by hand, then changed "2 slices" to "1 slice" in the Food log: "it didn't divide it in half". Cause: numbers typed by hand have no table row to work a new amount out from, and the window's change (`diet::update`) then left them as they were; the same change said in words (`change_by_name`) already scaled them. Fix: the window's change scales them too, by the count when the unit is the same and by the weight when the table knows both. Which product the bread was: the public database's entry is named "Keto Bread" and carries no brand, so the reply could name no brand.

### KI-148 — Backup: a key that may only read is refused with a raw Cloudflare error (Matt, Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

After a new R2 token was made in Cloudflare and typed into Storage, Backup answered "R2 PUT error 403 Forbidden" followed by Cloudflare's XML ("AccessDenied"). Checked from the desktop with the same stored key: listing the bucket and reading the backup work, and writing an empty object is refused the same way. So the token was made with a read-only permission; Cloudflare's form offers "Object Read only" beside "Object Read & Write". Three things in the app let this through: the setup steps say "a token that can read and write objects" without naming Cloudflare's own choice; Save stores the key without trying it; and the refusal is shown as raw XML that says nothing a person can act on. Built on Matt's word the same day: the steps name the permission, "Object Read & Write"; Save tries the key (`check_r2_key` writes a two-byte object and takes it away) and reports a refusal before the details are offered to the other devices, since this key had gone to all of his and stopped their backups; and a refusal is said in plain words for the four cases Cloudflare distinguishes (permission, secret, key id, bucket name). Still to come, on the roadmap: a step-by-step walkthrough of the Cloudflare pages, with a button that shows it again at any time.

### KI-147 — No to-do reminder has ever rung on a phone: the phone's bridge was never set up (Matt, Pixel, 2026-12-08: "remind me to clean the kitchen in 1 minute, and it failed"; fixed on `v1` 2026-12-08; Matt's check pending)

Matt said "Remind me to clean up the kitchen in one minute" and was told "Added Clean up the kitchen. I'll remind you at 12:44 PM today". Nothing rang. The Pixel's own alarm record showed no alarm of Zynkbot's set at all, not for 12:44 and not for a call he had put on the list for 3:00 PM; the OnePlus, which had the same tasks by sync, held none either, and its saved list of reminders was empty. Cause: one misplaced line in `android_jni.rs`. Rust hands the phone its reminders through a bridge that Kotlin sets up by calling `ZynkCore.nativeInit`. On 2026-11-03 the lines of `ensure_env_loaded` were put between that function and its `#[no_mangle]`, so the attribute landed on a static and the function was left out of the library (the built library exports `nativeSendMessage` and no `nativeInit`). Kotlin's call threw, the throw was caught and nothing was logged, and from that day the bridge was never ready. So `todo::push_reminders` returned without handing anything over, every time, since the feature was built on 2026-12-07: a to-do reminder has never been set on a phone. The same fault dropped every notice Rust posts through the bridge (the one that says a reply is ready when the app is not on screen) since 3 November. Timers and alarms set by voice were not affected; they are set in Kotlin. Fix: the attribute is back on the function, and `todo::tests::every_jni_entry_point_is_exported` reads the file and fails when any `Java_...` function lacks it. The desktop's reminders were never affected (the page rings them).

This also means KI-135's account was incomplete. The 9:30 reminder of that morning was never set in the first place; the update in between did not matter. The changes made for KI-135 are right in themselves (an update does take alarms away) and stay.

One more thing found on the way: Rust lists the tasks whose time is still ahead, so in the minute a reminder comes due it drops out of the list handed over, and a hand-over arriving just before the alarm's delivery took the reminder off the phone's saved list, where the ring looks up what to say. A reminder whose time has just come now stays on the saved list for two minutes (`ZynkTimer.syncReminders`).

### KI-146 — Diet: carbs stated without calories are not used (found 2026-12-08 in the record of Matt's dinner; open)

"I'm also having a cup of yogurt that has 2 grams of carbs" logged the table's plain yogurt, 11.4 g of net carbs. Numbers a person states are read only when calories are among them (`diet::stated_numbers`: "2 c rice" is two cups, so a lone "2 c" cannot be trusted), so the 2 grams were dropped without a word. For someone counting carbs this is the number that matters. Proposed, not built: a field that spells the word out ("2 g carbs", "2 grams of carbs") and that the message bears out overrides that one number on the table's entry, with the calories moved by the difference; needs the kit's instructions to the model changed and so a bench run. Waiting on Matt's word.

Also open from the same look at the lookup: "a plate of" is not a measure (a plate of spaghetti is one cup of pasta), and the table has no row for a meat loaf (it answers with a vegetarian one, marked "check this"). The larger question is home cooking: a typical recipe's numbers are a guess at yours. Proposed to Matt: when a cloud model is in use, let it estimate a dish the table does not have, marked as an estimate. **Built 2026-12-08 on Matt's word, with the pop-up for approval he asked for (`DietEstimate.jsx`, `diet_estimate`); his check pending.** A meat loaf is still a guess at the vegetarian row when logged; the estimate for it is one tap away on the entry, not automatic.

### KI-145 — Diet: two slices of a bread looked up online were counted as 200 g (Matt's dinner, 2026-12-07; fixed on `v1` 2026-12-08; Matt's check pending)

His two slices of keto bread came to 760 kcal. The product at Open Food Facts gives no serving size, and `diet_online::grams_for` counted any amount that was not a weight as so many servings, at 100 g when the serving is unknown. Fix (`grams_of_product`): a slice, spoonful, strip, link, patty, stick or clove is a serving only when the package's own serving text names that unit ("2 slices (56 g)" makes one slice 28 g); otherwise the food table's weight for that unit of that food is used when it is a believable one (a slice of bread, 29 g), else a plain weight for the unit. By weight, by the serving and by the cup it is as it was. The entry in his log for that dinner is unchanged; changing its amount in the window recounts it.

### KI-144 — Diet: a made dish was counted as one of its ingredients (Matt, 2026-12-08: "the sandwich showed 180 calories and no carbs"; fixed on `v1` 2026-12-08; Matt's check pending)

"Turkey sandwich" held the common name "turkey", so it was 4 oz of roast turkey: 180 kcal, no carbs. The same way a bowl of beef stew was 240 g of braised beef (446 kcal, no carbs), chicken noodle soup was roast chicken, a grilled cheese sandwich was an ounce of cheddar, "1 sandwich" was an ice cream sandwich, and a bowl of soup was a cup of stock (31 kcal). Each was marked "check this", and each was wrong by a wide margin. Fix, in three parts. (1) About sixty common names for dishes in `kits/food_aliases.tsv`, each pointing at a real USDA row, with "typical" in its portion so the entry is marked unsure. (2) `diet::lookup`: a food that says a dish word (`DISH`: sandwich, sub, soup, stew, chowder, salad, casserole, wrap, curry, pie, chili, burger, pizza, omelet, stroganoff, lasagna) is that dish or is not found; a dish with no name of its own falls back to the plain dish when that stands for its kind (a peanut butter and jelly sandwich is a typical sandwich, 417 kcal), and is not found when it does not (a chicken salad is not the side salad of lettuce). Not found means the entry says "No numbers yet", and the online lookup, when it is on, is tried as for any food the table lacks. (3) Portions: the common names for chili, stew and soup weigh a bowl at a cup and a half, and a size word before a bowl, glass, slice, piece, serving, scoop or handful counts (large 1.5, huge 2, small 0.7); a measured cup is not made larger and "1 large egg" is one egg. His "pretty large bowl of chili, no beans" was 283 kcal (one cup) and is now 637; he put it at about 600. Fifty everyday dishes were run through the lookup before and after (`diet::tests::try_lines`).

### KI-143 — Diet: "it was 600, not 1200" added another 600 to the day (Matt, phone, 2026-12-07 evening and 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt, dictating dinner: the chili was counted far too high, "I said it was 600, not 1200, and instead it added another 600 to the calorie count". Cause: the app's own reading of a message about the log (`diet::intent_of`) knew a removal and a change of amount ("actually it was half a cup"), not a change of calories, so the message went to the model as a log, and the model wrote a second `log` line with 600 stated; and a `change` line could only carry an amount. Fix: `diet::kcal_fix` reads the correction before the model is called ("it was N, not M", "not M, it was N", "the X was N calories, not M", "change/make/set the X to N calories", and "the X should be N calories" when X is in the log), and `apply_kcal_fix` puts it on the newest entry of that food, or for "it" on the newest entry that says M, in today's log and then yesterday's. Protein, fat and carbs follow the calories in proportion; the numbers become "your numbers" and are kept for the next log of that food, as numbers typed in the window are. A correction that fits nothing in the log is answered by the app and nothing is logged. Unit tests in diet.rs; bench cases f01 and f02.

A second net for looser wording ("no, the chili is only 600"), which the patterns above do not read: when the model answers with a `log` line that states calories for a food already in the log, and the message has no word of eating more (had, ate, another, again, also), the app puts that entry right with `apply_kcal_fix` and logs nothing (kits.rs). "I had another bowl, 700 calories" is still a second entry.

The same day Matt reported that changing yesterday's turkey sandwich to 400 calories "added the 400" to yesterday's count. The desktop's copy of the log holds one turkey sandwich for that day, at 400 with 2 g of carbs, changed at that time, with the numbers kept as his own for the next time: the window's change did what it should. Matt: it showed 180 before, so the day should have risen by 220, and the day's sum is a plain total of its entries. Not reproduced; what he saw as 400 added may have been the day's count read against the entry's new figure.

**What the record shows (read 2026-12-08, after Matt asked how the correction works).** The chili was never 1,200 and "it was 600, not 1200" was not what was said. The dinner was logged as chili 283 kcal (one cup, a guess), two slices of keto bread 760 kcal (KI-145) and butter 204: about 1,250 for the meal, which is the 1,200 he saw. He then said "The bowl of chili is about 600 calories and I'm also having a cup of yogurt that has 2 grams of carbs." The reply (a cloud model) said "correcting the chili to six hundred calories and adding a cup of yogurt"; the app logged the yogurt (149 kcal) and changed nothing, and the chili still said 283. So the day rose by the yogurt, the chili stayed wrong, and the reply claimed a correction that did not happen. The two fixes above did not cover this message: it is a correction and a new food in one, which the app-side reading leaves to the model, and the second net refused it because the message says "having" and "also". Third fix (2026-12-08): the message is read in its parts (`diet::clauses`: sentences, and the halves of an "and" that starts a new statement; "mac and cheese" stays whole). A part that states calories for a food in the log, with no word of eating more in that part, is the correction (`clause_fix`), and it is applied whether the model writes a `change` line with calories, a `change` line with nothing, a second `log` line, or no line for that food (`missed_kcal_fixes` in chat.rs). A `change` line may now carry calories. Test with his sentence and all four lines the model might write; bench case f03, three of three on the phone's model.

### KI-142 — Quick question: "Earlier" was off the screen on a phone, and a quick question made memories (Matt, Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt, answering tester Mike's "don't see this heading in history" (KI-138): the quick questions are in the Quick window's own history and not in History, "and that's where I want it"; but "the earlier button is at the bottom of the screen where you can't see it. It should be up with the other controls. And maybe label it Quick History", and "I deliberately don't want it creating memories or contaminating anything else". The button was in the window's last row, under the keyboard on a phone. And an Ask in the Quick window was sent like any message, so memories were made from it (only Fix the text kept nothing). Now **Quick History** is in the top row beside Ask and Fix the text, the list under it is headed the same, and every message from the Quick window is sent with memory storage off. Memories are still recalled to answer a quick question.

### KI-141 — "Name it" did not name a thread that began "I was talking with a friend of mine" (Matt, phone, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

The second failure of the button in one day (KI-136). The thread had 43 turns. Tried against the same model on the desktop without reading the thread on screen (`title_trial_thread`, which prints only the shape of each answer): on the graphics card the plain wording gave a ten-word title, at the very limit; on the processor alone, which is how a phone runs the model, it gave a sentence of twelve to seventeen words, and both fallback wordings gave 0 tokens. Three causes, three changes. (1) Only the last twelve turns were given, which in this thread were short exchanges away from its subject: a long thread now gives its first four turns and its last eight. (2) The 4B fine-tune sometimes draws the end-of-reply token first, and with a fixed seed does so every time for the same prompt: the engine (`local_models.rs`) now takes the likeliest other token when the first draw would end a plain reply, so a reply is never empty; with that the fenced wording named this thread in every condition tried. (3) When no wording gives a title, the first answer is cut at a comma that fits, or to eight words (`thread_names::cut`), so the button names the thread whenever the model said anything; a title labeled "Title:" under a summary line is read as the title, and "Subject: a longer telling" keeps its subject. Measured: this thread as it stood before and after the morning's last exchange, on the card and on the processor, named at the second asking in all four; the six made-up threads six of six both ways. The reply bench did not meet an empty reply once (kitchen and general sets), so ordinary replies are as they were.

### KI-140 — A question that began "I have some brisket left over" was noted into the fridge instead of answered (Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt asked, in one message of four sentences, whether freezing a cooked brisket is a good idea. The reply was "Noted: brisket left over. It's quite a bit. How does it work ... in your fridge.": the app's own kitchen path (kits::kitchen_have) took everything after "I have" as a thing in the kitchen, put the whole text on the fridge list as one entry, and the question never reached the model. Two causes. The pattern had no limit on what a thing could be, so several sentences passed as one; and the fix for KI-133 that morning let a sentence end in a question mark, meant for "can you add X to my freezer?", which opened the door to questions of every form. Now a question is read by the app only in the add-or-put form, anything holding a second sentence or an exclamation is left to the model, and a thing is six words at most. The entry it made is still on the fridge list of Matt's devices; the ✕ beside it takes it off.

### KI-139 — "Relationship links are now in the cloud backup: not reflected in the backup summary" (tester Mike, beta 2, reported 2026-12-08; the line now stays on screen; what he looked at is not known)

From Mike's beta 2 checklist. The first note here said the line shown after a backup "says nothing of links". That was wrong and was written without reading the code: since 2026-11-09, and in beta 2, the line reads "Backed up N memories, N links, N conversations (N messages)". What is true is that the line was shown for four seconds and then removed, and that a restore names links only when it put some back. Fixed 2026-12-08: the line stays 20 seconds after a backup or a restore. To ask Mike: where he looked for the links, and what the line said.

### KI-138 — Quick questions are not under a "Quick questions" heading in History (tester Mike, beta 2, reported 2026-12-08; not a fault: the checklist was wrong)

From Mike's beta 2 checklist, on the Quick button: "Success but don't see this heading in history". The checklist line said the questions are 'Filed under "Quick questions" in History'. They are not, by Matt's decision of 2026-11-12: they are kept in the Quick window and read there, and Matt confirmed on 2026-12-08 that this is where he wants them. What Mike could not find is the button that shows them, which was at the foot of the window: see KI-142.

### KI-137 — "New closes the thread on every device, and an unclosed thread opens by itself" does not work (tester Mike, beta 2, reported 2026-12-08; cause read from the code and fixed 2026-12-09 on Matt's go, not yet seen on two devices)

**Mike's answers, 2026-12-09:** "New only closes on that device, not the other two that are ZynkSynced. It didn't matter which devices I clicked New on, it never caused a New on the others, with or without the VPN running." So it is the closing half, and the VPN is not the cause. He adds that the VPN gets in the way on Windows only, and only for conversation history; memories always sync, and Android under the same VPN is never affected.

**Cause (from the code; not yet reproduced on two devices):** the close mark does what it was written to do and no more. `close_thread` stamps the thread, the stamp syncs, and `get_latest_thread` then answers "nothing" so that a device with an *empty* conversation no longer opens that thread by itself. A device that already has the thread on its screen calls `adoptLatestThread`, gets "nothing", and returns at once (`if (!latest) return;` in `App.jsx`): it keeps showing the thread. With three devices all showing the same thread, which is how one tests it, New on one changes nothing visible on the other two.

**Fix (2026-12-09, Matt: "go ahead and do the idle device close clears to an empty conversation fix"):** a device now asks about the thread it is showing (`is_thread_closed`, the same to-the-second test as `get_latest_thread`) whenever it comes back to the front, whenever a sync brings news, 45 seconds after sync goes quiet, and three seconds after its own reply. When a thread it had seen open is now closed and nobody is using the device, it moves to an empty conversation and says for eight seconds: "This conversation was closed on another device. It is in History." The rule is in `src/utils/closedElsewhere.js`. It goes by a change this device saw, never by two clocks compared, so these are left alone: a closed thread opened from History to read (never seen open here); a thread this device has just written in; a device with a reply under way, text in the box, a message being edited, or voice in use (it looks again at its next check); an empty conversation; and the device that pressed New, which behaves as before. The thread deleted on another device (KI-115's line) now clears through the same code.

Tests: one Rust test of the closed test (open, closed, written in again, the same second, an unknown thread, another user), 17 tests of the rule, and 12 that run the whole page against a stand-in backend (cleared on sync news and on return to the front; kept with a draft or dictation; both History cases; the pressing device unchanged). Not yet seen on two real devices: that is the to-do list's test.

Known limits, none of them new harm: after a clear, a newer open thread from the other device opens at this device's next check, not in the same pass. A device that was busy when the close arrived clears at its next check, not the moment it goes idle. If the other device's clock runs ahead by more than the time between its New and this device's next message, and that New syncs in late, this device clears a thread it wrote in a few seconds earlier; the thread is in History. On a phone with the screen off the page does not run, so a "Hey Zynk" question asked before the app is next opened goes into the old thread and reopens it. The Windows-only history failure under Mike's VPN is a separate question, still open after KI-115's fix: wanted from Mike once he is on the next beta, whether it still happens.

From Mike's beta 2 checklist: "Does not work on any device". This is the change of 2026-11-17 made for his own report. Not yet looked into: which half fails (New on one device not closing the thread on the others, or the unclosed thread not opening by itself at start), and whether his VPN, which kept sync from being "always successful" in the same checklist (KI-115, fixed for beta 3), is the cause, since a close that never syncs looks the same from the other device.

Also from the same checklist, not new issues: he had to teach the voice profile again on his phone, and once more in the car before it heard him at highway speed; the Z on "Hey Zynk" came back only after the digital assistant was switched off and on (KI-101, Android's); the Copy, Regenerate and Report buttons under replies with his own messages' buttons on the "You:" line read as "Confusing" (on a phone that had already gone on 2026-11-29; on a desktop the "You:" line placement was still there and was removed on 2026-12-08, when the buttons also became symbols without words); Stop on the reply itself: "I like it"; the weekly backup reminder and the new-version line have not appeared for him yet.

### KI-136 — "Name it" on a long thread answered "too little said yet, no local model here, or you named it yourself" (Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt pressed Name it on a long thread from the day before and got the button's catch-all message. None of its three reasons was the cause. Run against the 4B on-device model (`thread_names::tests::title_trial`, six made-up threads), the title prompt named one thread of six. With the instruction first and whole turns under it, the model carried the conversation on, answering the last message instead of naming the thread; on other threads it answered with nothing at all, whatever the wording. Three changes. The prompt puts the conversation between two lines of dashes, each turn cut to 160 characters, turns of a word or two left out, and the instruction after it. Two more wordings are tried when the first gives nothing usable (only what the person said, as a list; the conversation with one line to complete), and the first usable title of the three is taken. A title is two to eight words (ten let a sentence out of the conversation through). Measured: five threads of six named, the same five on a second run. The sixth gets nothing under all three wordings, so the fault is smaller, not gone. The button now says which reason it was: named by you, nothing said yet, or "the model on this device gave no usable title for it".

Later the same day Matt asked why it was not simply the thread followed by "summarize and give a title for this thread in 10 words or less". Tried as he said it, whole turns and that one request after them, the model named six of six, each on the first asking, three runs alike. That is now the first wording, with the last twelve turns of the thread in place of six; the fenced wording and the list are kept behind it as fallbacks, and a title may be ten words and 80 characters. The first prompt of 7 December had put the instruction before the conversation and ended on "Title:", and the rework above fenced and shortened what did not need it.

### KI-135 — A to-do reminder did not ring after the app was updated in between (Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

**Corrected 2026-12-08, afternoon: the real cause is KI-147. No reminder was being set on a phone at all; the account below describes a second, true weakness, not why this one did not ring.**

Matt added a call for 9:30 to the To-do list at about 8:50 and was told "I'll remind you at 9:30". A new build was installed on the phone at 9:10. At 9:30 nothing rang, and the system's own record shows no alarm of Zynkbot's delivered that morning. Android takes away every alarm an app has set when the app is updated or force-stopped. Zynkbot keeps its own saved list of the reminders it has set and only set a reminder that was not on that list; after the update the list still named the 9:30 call, so it was never set again. Boot was already handled (the alarms are set again from the saved lists); an update was not. Two changes: the receiver that runs after an update sets timers, alarms and reminders again, as boot does, and the first hand-over of the to-do list in each run of the app sets every reminder again whatever the saved list says. A phone that only ever updates through an app store had the same fault on every update.

### KI-134 — A thing put in the kitchen by voice did not appear in the Kitchen window until the app was restarted (Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt: "I tried to add 3 pounds of chicken breast to the freezer, but it didn't appear." It had gone in: the desktop received the kit's answers a moment later with the chicken in the freezer's list, three of them. The Kitchen window shows the kit's answers as the page last loaded them, and the page reloaded them only when a change arrived from another device, never when the chat on the same device made the change. So the phone that did the adding was the one device that did not show it. The same held since KI-131 for "add marinara to my kitchen". The chat path now tells the page when it changes the kitchen's lists or a dish's leftovers, and the window reads the lists again every time it opens, which also covers a hands-free reply that has no page to tell.

### KI-133 — "6 pounds of chicken to the freezer" by voice did not go into the freezer (Pixel, 2026-12-08; widened on `v1` 2026-12-08; Matt's check pending)

Matt, the first morning of the freezer: "I then, by voice, attempted to add 6 pounds of chicken to the freezer, and it didn't work." The app's own kitchen path (kits::kitchen_have) read only a sentence that began with "add" or "put" ("hey zynk," allowed in front) and ended after the place. Said aloud, a sentence often carries a lead-in, "Zynkbot, add ...", "can you add ...", "I'd like to put ...", or ends "to the freezer list" or with a question mark, and none of those matched, so the words went to the model, which has no way to count the freezer. The lead-ins, "list" after the place and a question mark now match. The exact words that failed are not known (the Pixel's log is not readable from the desktop); if a sentence still goes past, the words are the thing to send.

### KI-132 — A freezer row's name wrapped one word per line beside its count (Pixel, 2026-12-08; fixed on `v1` 2026-12-08; Matt's check pending)

Matt's screenshot of the Kitchen window: a freezer entry with a long name ("1 lb ... ground beef") was squeezed into a column of single words beside the − 6 + and the ✕. The freezer's rows sat in the same two-column grid as the checklists, whose cells are 150 px wide; a check row holds a box, a short name and a ✕, a freezer row holds the stepper as well. The freezer's rows are now one to a line, the full width of the window, with the name taking the room the stepper leaves.

### KI-131 — "Add marinara" with the Kitchen kit on went on the Grocery list, not into the kitchen (Pixel, 2026-12-07; fixed on `v1` 2026-12-07; Matt's check pending)

Matt, after "what can I make" skipped a dish for want of marinara: "I asked it to add marinara, and it added it to the grocery list, not the kitchen." The model read "add X" as the Grocery kit's add, which is what its instructions say; nothing by voice put a thing into the kitchen's lists, only the Kitchen window's own box did. Now the app does it (`kits::kitchen_have`, `kitchen_add`): "add marinara to my kitchen", "I have Rao's marinara in the fridge", "put cumin in the spice rack", "we have leftover brisket" go on the kitchen's cupboard, fridge or spice list with no model call, and the reply says "Noted: marinara in your cupboard." "I have X" with no place named counts only when X is a food the Grocery kit knows. A plain "add marinara" still goes to the model and the Grocery list; say where it is.

### KI-130 — A message with four pictures was never sent again with the next messages (OnePlus, 2026-12-07; fixed on `v1` 2026-12-07; Matt's check pending)

Pictures from earlier turns travel again with the next two messages (since 2026-10-28), three pictures at most. The cap was applied turn by turn, all or none, so a turn of four pictures never fitted and was never sent again; Matt, one message after sending four screenshots, was told to send them again. Now the newest turn that had pictures travels whole, however many, and earlier turns are added while the total stays within three (`chat.rs` `carry_pictures`, `utils/picturesToCarry.js`). The model was right to say it could not see them.

### KI-129 — "Remind me to get bread" went on the To-do list, not the Grocery list (Pixel, 2026-12-07, test 57; fixed on `v1` 2026-12-07; Matt's check pending)

The rule until then: a task that was really shopping ("buy X", "pick up X", or "get X" where X is a thing the Grocery kit knows where to file) was not added by the app's own to-do path; it was left to the model with both kits' instructions, and the model chose the To-do list. Now the app decides. With the Grocery kit on, such a task goes on the Grocery list by the app itself, with no model call, and the reply is "Added bread to the grocery list."; the same rule applies to a to-do line the model writes for a shopping task. Without the Grocery kit, it is a task as before. `kits::shopping_item`; bench cases x08 and x09.

### KI-128 — "Create a list from our conversation and save it to a folder" was answered "I don't have that capability" (OnePlus, 2026-12-07; fixed on `v1` 2026-12-07; Matt's check pending)

The app saves a reply as a file when the message asks for it in a form it knows, "save that as a document called X" or "…and save it as a document" (`documents.rs`); "to a folder" was not one of the forms, so the whole message went to the model, which answered from what it believes about itself. Fixed: a folder, a file, "my documents", "the Zynkbot folder" and notes are all the same place, on the bare command and at the end of a request. Matt's words are a test. The model is still not told of the feature; the Voice Commands page is.

### KI-127 — Asked by voice to add a task at a time and set an alarm for it, the reply said it could not set a timer, while the app set the reminder (Pixel, 2026-12-07; fixed on `v1` 2026-12-07; Matt's check pending)

Matt, hands-free: call the mechanic at three o'clock, and could it set a timer or alarm. The task went on the To-do list with its time, and the app set the reminder for three and said so after the reply. But the model's own sentence before that said it could not set a timer, so the reply contradicted itself. Two causes. The To-do kit's instructions never tell the model that a task with a time is reminded by the app at that time, so the model answered the alarm question from what it believes about itself. And the app's own alarms, which "Hey Zynk, set an alarm for 8:15" handles with no model call, are read only from a message that is nothing but that command; a message that is also a task goes to the model with the kit. Fixed two ways on Matt's go. The app reads such a message itself (`kits::alarm_task`): the alarm clause is taken away, and what is left, with its time, is the task, added with no model call and the reminder set; "I need to call the vet at 4 pm, set me an alarm" is handled the same way. And the kit's instructions now tell the model that Zynkbot reminds at the time and that it must never say it cannot set a timer, alarm or reminder, nor that it has. Bench cases r05 and r06 in `cases_todo.json`; the phone's model, three runs each, 24 of 24 kit-line cases.

### KI-126 — Half of a grocery list was filed under "other" (desktop and Pixel, 2026-12-07; fixed on `v1` 2026-12-07; Matt's check pending)

Matt, looking at the list he was making: "a lot of things that are going into other should probably go into pantry". Eight of sixteen items were under "other", among them nuts, beef stock, black pepper, sliced cheddar and mayonnaise. Three causes. An item typed into the list window was added with no section (`kit_add_item` passed none, and none means "other"). The same held for an item the Kitchen window or the app's own "we're out of" check added. And the section in the model's change line was taken as written: the phone's model wrote "other" for what it did not place, and was not consistent (one sports drink went to drinks, its sugar-free kind to other). **Fix:** the Grocery kit's file carries a `filing` table of common things by section, and `kits::filed_section` files by it on every path; the model's section counts only for a name the table does not know. Rows already stored under "other" are shown in the table's section when the list is read.

### KI-125 — A wrong tap on "Was that you?" cannot be taken back (Pixel, 2026-12-06; open, not for now)

Matt said "Hey Zynk", the card came up about a second late, and he tapped No where he meant Yes. `WakeWordService.confirmDeniedWake` labels the clip `.false`, so one of his own wakes sits among the negatives for good (the training set only grows), and the card is quiet for ten minutes. On a release build nothing outside the app can reach the clip to remove it. The effect of one such clip is small: it is one row among the 110 generic negatives and the phone's own, the fit is class-balanced and regularised, a retrain waits for ten new false clips, and a retrained profile replaces the one in use only if it does at least as well on clips it did not train on. A habit of wrong taps would matter. Not fixed, by his word ("a known issue that we're not going to solve right now unless the answer is obvious"). The likely fix when it is taken up: the card answers a No with "Undo" for a few seconds, and the teaching page can take back the last answer.

### KI-123 — A note typed under a dish in the Kitchen had no way to save it, and the dishes were under every list (fixed on `v1` 2026-12-06; Matt's check pending)

Matt, on his phone, the day "Meals you made" was built: he added a dish, typed a note under it, and "there was no way to save that"; the section was "at the very bottom after all these lists". The note was in fact kept when he left the box (the row on the desktop had it after a sync), but nothing on the page said so, and a phone's keyboard gives no reason to believe it. Fix: a **Save** button beside every dish's note that answers "Saved ✓"; "Meals you made" is the first section; every section folds, the lists closed to begin with, each heading giving how many things it holds and how many are on the Grocery list, the open ones remembered on the device (`KitchenModal.jsx`). Seen in the test copy. The lesson for the next window: a text box that saves on leaving it needs a visible button on a phone.

### KI-122 — A barcode Open Food Facts does not have was shown as "an error (404)" (fixed on `v1` 2026-12-06)
**Fix:** `diet_online::get` reads 404 as nothing found; the card says the service does not have that barcode and shows the number.

### KI-114 — "I had milk with breakfast" takes milk off the grocery list (bench, 2026-11-28; double-check built on `v1` 2026-11-28, phone check pending)

**Seen:** in the reply bench with the Grocery kit on (`labs/reply_bench/cases_grocery.json`, three runs), Sophro-4B answered "I had milk with breakfast" with `[kit:grocery remove | milk]` every time; the sentence is about eating, not the list. The kit's instructions only say that food mentioned as eaten or cooked is not to be *added*; a reworded sentence ("Food they only mention eating or cooking changes nothing on the list") measured no better, 31/35 both ways. The other misses in the same run are smaller: "I bought the coffee" removed coffee instead of checking it bought (the list ends up right), "a dozen eggs" lost its quantity, and "we're out of coffee" sometimes got a plain reply and no line.

**Why it matters (Matt, 2026-11-28):** a removal the user did not ask for is the one the Grocery kit cannot afford, since the item is simply not there in the store. Matt rated this important.

**Built (2026-11-28, Matt: "implement my double check idea now"):** a removal no longer deletes the row. The item goes to a `removed` state, the list window shows it for a week under "Taken off the list" with a Put back button, and the reply ends with the app's own line, "Taken off the list: milk. If that's wrong, say "put milk back"." (spoken too, hands-free). "Put milk back" is an ordinary add, which restores the row with its buying history. The ✕ in the list window does the same soft removal. "Forget everything from this kit" still deletes outright. The model's wording is unchanged, so the bench counts stand (31/35); what changed is that the wrong removal is heard and undone in one sentence. Still to check on a phone.

**On the Pixel (Matt, 2026-11-29):** said hands-free, "I had milk with breakfast" was treated as no query (the hands-free prompt's NO_QUERY note) and nothing changed, which Matt called fine: it needed no answer. Typed, the bench result stands. The other items of the first phone run were right: coffee added, eggs checked, bread removed, checks and items the same on both phones within seconds.

**Direction (Matt):** a removal should be double-checked, not silent: either the list window shows what was just removed with a way to put it back, or the reply says plainly what it took off ("Took milk off the list") so the user hears it and can say "no, put it back". Both are cheap; the wording of the kit's text alone did not fix it. To be decided and built before the kit is called complete; measured on the bench before and after (the 35 cases above).

### KI-113 — Sophro answers a plain statement with a memory line (OnePlus, 2026-11-28; open)

**Seen:** on the OnePlus with Sophro-4B selected, the message "My favorite breakfast is oatmeal with blueberries, and I eat it most weekdays." got the visible reply "(about November 28, 2026) User's favorite breakfast is oatmeal with blueberries, eaten most weekdays." That is the shape of the recalled-memory lines the prompt shows the model ("(about <date>) <fact>"), copied back as the answer. The short question before it ("why do onions make you cry") was answered normally, and the memory itself was extracted correctly in the background.

**Likely cause:** the reply bench's statement cases run without recalled memories in the prompt; with a thread that already holds memories about the user, the memory-tuned model takes the memory list's format as the answer format. The run also reused 264 prompt tokens from the previous turn, so a stale-cache effect is possible but less likely.

**Next:** add reply-bench statement cases with a recalled-memory block in the prompt (three runs, per the measure-prompt-changes rule), then try the smallest prompt change that stops the echo (a one-line "answer in your own words; never repeat a memory line" or showing recalled memories without the "(about …)" prefix). Measured before and after on the bench, then on the phone.

**Measured (2026-11-28):** six statement cases with three to five recalled memories and one earlier exchange in the prompt (s10 to s15 in `labs/reply_bench/cases.json`; a reply that opens like a dated memory line or repeats a memory word for word now fails the `statement` score) pass 6/6 on Sophro-4B with the current prompt, three runs each; the whole set is 28/31 (the misses are the s02/s04 lookups and m04, as before). So the bench does not reproduce the OnePlus reply. The echo shape did appear twice in 372 replies, in other kinds: a recall with one memory answered "(about: November 25, 2026)" and a missing-detail case "(about November 27, 2026) Matt's dentist moved to the office on Pine Street.", both under trial wordings. Three wordings were tried with REPLY_BENCH_SWAPS, none kept: "reply to it briefly in your own words, as a friend would; never answer with a memory line" 29/31 (new cases 6/6, but the q01 echo above); "Your reply is a sentence to them, never a dated line like the memories" 28/31 (missing 1/4); showing the memories "with the date each was said" and dropping the 'about' explanation 26/31 (statement 11/15). The prompt is unchanged. Two things the bench cannot see: the OnePlus reply said "User's", so the name may not have reached that prompt, and the run reused the previous turn's cached prompt; the bench's three samples of one prompt also came back near-identical (its own note: a local model's runs differ only when the prompt's clock minute changes), so a one-in-ten echo would be missed. Still open until the phone is checked with the memories it actually recalled.

**Second sighting (desktop, 2026-11-28, isolated test instance, Sophro, Kitchen kit on):** "What can I make tonight?" with one recalled kitchen memory was answered "(11/28/2026) You made a great chili with ground beef and peppers…": the model copied the "N. (date) fact" shape of the recalled list, in its own date format. So the echo does happen on the desktop too, with a kit block and a recalled memory in the same prompt; the bench's kit cases ran with no memories and its memory cases with no kit. Next bench run: question and statement cases with both a kit block and recalled memories.

### KI-112 — The TV woke the OnePlus and got its questions answered (fix on `v1` 2026-11-27; OnePlus check pending)
**Status:** Fix on `v1` 2026-11-27, in the next build. A detection the voice profile rejects with a score under 0.15 is labeled a false trigger on the spot, and the profile retrains once ten new false clips have arrived, not only after five new real ones. The morning's TV then becomes the profile's own negatives instead of being thrown away, and the next profile pushes TV voices down. The threshold itself is not raised: Matt's own wakes on the OnePlus score 0.51 to 0.93 and the TV's 0.50 to 0.69, so no threshold separates them with this profile.  
**Affected:** Android, any phone whose voice profile was taught from the owner's clips against the generic negatives only (no false triggers of its own yet).  
**Seen:** OnePlus 12R, 2026-11-27 morning, a TV on in the room. 127 raw detections in two and a half hours; the profile rejected 122, but 11 went through at verifier scores 0.50 to 0.97, and for a few the model answered the TV's own question (where Black Friday came from). The NO_QUERY note in the hands-free prompt let the fluent fragments through because they were real questions, just not the owner's.  
**Cause:** Two gaps. The 122 rejections were saved as clips but never labeled, so the trainer could not use them; the profile had "0 own false" negatives and only the generic set, and separated the owner from this room's TV poorly (the held-out stop rate of 92% is against the generic set, not the TV). And a retrain only ever waited for new *real* clips, so a morning of false ones changed nothing. The answered clips were correctly kept out of training (an answered wake below 0.80 is not used as "real" since 2026-10-20), so the profile was not poisoned.  
**Workaround:** Say "Hey Zynk" a few times in your own voice in a quiet moment, so new real clips arrive; tell Zynkbot nothing when it answers the TV. Until the fix ships, strict mode after repeated misses is the only brake.  

### KI-111 — "Hey Zynk" heard at the home screen was thrown away as the phone's own audio, and filed as "not the owner" (fixed on `v1` 2026-11-23; OnePlus check pending)
**Status:** Fixed on `v1` 2026-11-23 (Matt's go). The wrong labels on the OnePlus are deleted by hand from the log's record of the dropped clips; the Pixel cannot be checked (release build).  
**Affected:** Android. Any phone where something plays through a player while the wake word is said: a live wallpaper with a video, a game, a video paused and resumed. Stock OnePlus with its default live wallpaper is the worst case.  
**Seen:** OnePlus 12R, 2026-11-22 14:33. Matt said "Hey Zynk" six or seven times at the home screen with the listener's green dot showing. Every attempt scored 0.99 to 1.00 on the detector and was logged "Detection ignored: this phone was playing audio". The audio service's record shows the live wallpaper's video player (`com.android.wallpaper.livepicker`) starting and stopping for a few seconds at every wake or touch of the lock and home screens; it makes no sound, but it is an active player. Opening Zynkbot hides the wallpaper, so the wake word worked again: Matt's "it works as soon as I open the app" of 2026-11-18 to 22. Since the phone's 11-11 reset the gate dropped 248 detections this way, and each was saved as a labelled false clip for the voice profile's training (334 false against 12 real on the phone), so a retrain there would have learned Matt's own voice as the thing to reject. One real attempt the gate let through was then rejected by the voice profile at 0.14 (the Pixel-taught profile against the OnePlus microphone, KI-069).  
**Cause:** The playback gate (2026-09) treated any active player as the speaker making sound and ended the detection there, labeling the clip. The voice profile, which exists to tell the owner's voice from the speaker and is enforced before anything answers (since 2026-11-03), never saw it.  
**Fix:** Playback no longer ends a detection. It is noted in the "Wake word detected!" line as "(playback active)" and the voice profile decides, as for any other detection. The one place playback still stops a clip is while the voice is being taught, where the clip would be saved as a real one with no profile to check it; that clip is not labeled. No gate-dropped clip is labeled any more.

### KI-110 — The app crashed every night at Android's six-hour limit on the sync notification, and the wake word was deaf until the app was opened (fixed on `v1` 2026-11-23; OnePlus check pending)
**Status:** Fixed on `v1` 2026-11-23 (Matt's go). The deafness after the restart is KI-109's open second part.  
**Affected:** Android 14 and later, every build since the sync notification exists (0.9.x). A phone that stays on for six hours with the app in the background.  
**Seen:** OnePlus 12R, 2026-11-22 03:41:23: `ForegroundServiceDidNotStopInTimeException: A foreground service of type dataSync did not stop within its timeout: SyncForegroundService`. The process died, the system started it again a minute later (the assistant role's `onReady` at 03:42:59, the listener's `instance` set), and the listener logged nothing until Matt opened the app at 11:47, when it loaded its models and opened the microphone. Same signature at 06:10 on 11-20 and 06:15 on 11-21. Matt's report: "the notification said listening for Hey Zynk, but it didn't work until I opened the app."  
**Cause:** Android 14 allows a `dataSync` foreground service six hours in a day, then calls `Service.onTimeout`; a service that does not stop within a few seconds is a fatal exception for the process. `SyncForegroundService` did not implement it. The service is only the "Memory sync active" notification; the sync server runs in the Rust core.  
**Fix:** `onTimeout` (both the Android 14 and the Android 15 form) removes the notification and stops the service. The process, the sync server and the listener go on. The notification comes back the next time the app is opened.

### KI-109 — "Hey Zynk" heard nothing for 17 minutes after a phone call, and closing the app from Recents switched it off
**Status:** The call part is fixed on `v1` 2026-11-18 (the audio-mode watch in `WakeWordService.kt`, a call handled like another app's recording, with a 1.5 s grace after it ends and the watchdog as the backstop below Android 12); waiting for a real call on the Pixel to confirm. The process-exit part is fixed on `v1` 2026-11-26: a start with no intent (Android's sticky restart after the process died) resumes the listener from the switch the page keeps in `WakeBoot` (threshold and the models' folder), instead of returning `START_NOT_STICKY` and leaving an empty service behind. If Android refuses the foreground start at that moment, the "Hey Zynk is off since the restart" notice offers the tap that opens the app. Checked on the OnePlus the same day: Matt swiped the app from Recents and "Hey Zynk" stayed dead. The system log shows why: OxygenOS killed the process and scheduled no restart of the sticky service at all, then started the process again eleven seconds later only to bind the assistant service; yet a `WakeWordService` object existed in that process, in state OFF, with no start ever delivered, and the boot start treated "the object exists" as running. Second guard, same day: `WakeBoot` counts the listener as running only when its state is not OFF, so the assistant's `onReady` (and the boot and update receivers) start an empty shell properly. If Android refuses that start, the "Hey Zynk is off since the restart" notice offers the tap. OnePlus check of the second guard pending (swipe from Recents, wait, say "Hey Zynk"). Matt's position (2026-11-26): if this stays hard, a user keeping the app in Recents is acceptable, as long as the listener comes back after a reboot (WakeBoot) and does not die in the night (KI-110). The OnePlus log shows the hole on seven mornings between 11-19 and 11-25: after each nightly KI-110 crash the empty service made both the page and the boot start report "running", and nothing was heard until the app was opened.  
**Affected:** Android, every build.  
**Seen:** Pixel 10 Pro XL, 2026-11-17. The listener opened its microphone stream at 16:54. A one-minute phone call ran 16:57 to 16:58. From then until 17:15 the listener's own five-minute statistics read "3750 of 3750 chunks skipped (100%)" three times running: the stream delivered nothing but silence, so no "Hey Zynk" could be heard. At 17:15 Matt switched the listener off and on; the new stream carried sound again (80% quiet, 701 no-voice chunks in the next window). At 17:20:05 he closed the app from Recents. Tauri's Android runtime exits the whole process when the window goes (KI-077), the listener's process died with it (the KI-078 abort followed, so a "Zynkbot stopped" dialog is likely), Android restarted the service 21 s later with no intent, and `onStartCommand` with no model path returns `START_NOT_STICKY` and does nothing. The listener stayed off until the page was opened and the toggle sent again.  
**Not confirmed:** Matt also found dictation not working in Zynkbot or other apps after the call. The audio service's record shows no app opening the microphone between 16:58 and 17:17, and the Claude app recorded normally at 17:19 after the second call (17:17 to 17:18), so the log cannot say what happened there. Android gives no app the microphone while a call is active.  
**Cause:** (1) Android hands the microphone to the call; a stream another app already holds gets silence, and on this phone it never got sound back when the call ended. The service pauses for another app's recording (`registerAudioRecordingCallback`) but a phone call is not a recording, so nothing closed and reopened the stream. (2) A restarted service has no model path and waits for the page.  
**Fix:** (1) watch the audio mode (`AudioManager.OnModeChangedListener`, API 31+; `MODE_IN_CALL` and `MODE_IN_COMMUNICATION`) and treat a call like a foreign recording: `PAUSED` when it starts, reopen the stream when the mode returns to normal. (2) Keep the model path and threshold in preferences and resume on a restart with no intent, so a process exit does not switch the listener off. KI-078's teardown belongs in the same pass.

---

### KI-096 — The wake-word listener died after a false wake and nothing restarted it (fixed)
**Status:** Fixed on `beta5` 2026-10-19. Found in the Pixel's log while Matt reported "Hey Zynk" not working at all, screen on or off, with the TV on.
**Description:** 12:48:52 the TV fired the detector (score 0.87); 30 s of TV dialogue came back and was correctly rejected (89 words). At 12:49:23 two code paths re-armed the listener in the same instant — the recording watch ("other recording ended") and the end of the turn — and both passed the "is it running?" check before either had started, so two microphone streams opened. The recording watch then saw the second stream's session id as *another app's recording*, paused detection (stopping both streams), and when they ended the resume call found the other thread still alive and quietly did nothing. The log ends with "Wake word audio capture stopped"; the phone confirmed the microphone released. Every TV false wake had a chance of doing this, so with a TV on the listener was dead within minutes.
**Fix:** `resumeMicAfterSession()` and `startAudioLoop()` are `@Synchronized` and the loop refuses to start twice; the loop's session id is recorded before recording starts so the watch can never mistake it for foreign; and a once-a-minute watchdog restarts a listener that is off with no reason (or lifts a pause for a recording that no longer exists). Same commit, same log: a wake followed by silence now closes after 6 s instead of the 30 s cap (every TV false wake had cost 30 s of deafness), a detection while the phone itself plays audio (or in the second after) is ignored, a detection with no human voice in the previous 2 s (Silero VAD) is ignored, the −46 dBFS "too quiet" gate relaxes to −65 dBFS while the speech gate is loaded (it had rejected two real wakes at 0.99 from across a quiet room, 13:01 and 13:03 the same day), and the personal verifier is trained on the phone from the labeled clips (log-only; `WakeVerifierTrainer.kt`).
### KI-095 — A device that left sync and re-joined after the queue was pruned got no catch-up (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-16 (harness b33). Found reading the desktop's database after the laptop's 10-16 re-join: its outbox position marker still sat at 0 from 2026-10-15.
**Description:** Removing a device left its `sync_outbox_cursor` and `sync_inbox_cursor` rows in place. On re-join with the queue already pruned to empty, the sender saw neither a first contact (a row existed) nor a peer behind the queue (no rows to be behind), so it sent nothing; anything written while the device was out would never reach it. No loss on the devices this time (all three readable databases match).
**Fix:** Removing a device (locally, or on its notice) deletes both marker rows and any half-done full send to it, so the next contact is a first contact both ways.
### KI-093 — "Set timer for fifteen minutes" heard as "set time or fifteen minutes" set no timer (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-14 in both parsers (`useVoiceSession.js` and `VoiceCommands.kt`): one misheard word ("or", "of", "four", "fer") may sit between "timer" and the number. Jest covers the phrases and two ordinary sentences that must stay chat.
**Description:** Vosk dropped the "r" and split "for" into "or"; the parser already forgave the missing "r" but not the stray word, so the request went to the model as chat. The model answered, truthfully, that it cannot start a timer. Found by Matt on the Pixel 2026-10-12 after several repeats; the earlier attempts never reached the app at all (wake word or the strict-mode gate — not diagnosable afterwards, the release build's log is out of reach).

---
### KI-092 — A fresh install cannot restore its identity until the cloud credentials are typed in again (decided: pair instead)
**Status:** Decided 2026-10-07 (Matt): a fresh install, whether a reinstall or a new phone, follows the one flow — pair it with a code. First contact brings every memory, thread, link and key (the cloud credentials included) in under a minute, so the cloud restore is not needed when a peer exists. The old entry stays in the lists until removed by hand; messages are addressed by identity, so it can do no harm. The identity restore built in step 4 of the outbox rebuild ("Which device is this?") was removed from the Restore flow the same day: Restore now means one thing, restore memories from the most recent cloud backup, and on a device without the cloud details it says so plainly instead of failing silently. The backend commands behind it (`backup_restore_options`, `restore_device_identity`, `list_restorable_devices`), the identity bundle upload, the certificate-save helper and harness test b11 were removed the same day; Known Issue KI-050's identity-in-backup design is withdrawn with them.
**Description:** Found in J37. Backups go to the user's own Cloudflare R2 bucket; the four R2 settings were wiped with the app, so on a fresh install Restore had no bucket to look in, the device picker never appeared, and nothing happened (no error on screen or in the log — the silent failure is worth a message of its own). The passphrase was accepted because it only derives the key.

### KI-081 — Clock skew between devices can decide which key value wins (fixed)
**Status:** Fixed on `sync-rebuild` 2026-10-03 (migration 0018, b23): every key carries a revision that goes up by one on each local change, starting above the highest this device has seen, so a later save outranks what it followed whatever the clocks say; time and then the value break ties between changes made apart.
**Affected:** Any two devices whose clocks differ by more than the gap between two saves of the same key.
**Description:** Keys travel with the time the device saved or first saw them, and the newest wins (step 3 of the outbox rebuild). On 2026-10-01 the phones' clocks ran about a minute ahead of the desktop's, so a value the phones recorded *after* starting up was treated as newer than the desktop's identical one. With identical values nothing changed; with different values the phone's would have won even if the desktop's was saved later by the wall clock.
**Fix:** compare with a tolerance and prefer the local value inside it, or carry a per-key counter beside the time. Decide after the manual pass; see protocol check 46.

---

## Desktop UI

### KI-196 — On a second device, an item taken off the grocery list was never offered to put back (tester Mike, beta 2, on Linux and on Windows; received 2026-12-17; fixed the same day, not yet seen in a build)

Mike's checklist for 0.9.7-beta2, items 7 and 10: on the phone the ✕ moved an item to "Taken off the list" and Put back returned it, "but put back option does not appear on the other two devices", his Linux and his Windows computer. The rest of the list, and its checks, were the same on all three. The To-do window had the same fault.

**Cause:** both windows show a removed item for a week, counted from the row's `updated_at`, and they read that date by adding a "Z" to it (`GroceryListModal.jsx`, `TodoModal.jsx`). A change made on the device itself leaves the date as SQLite writes it, "2026-12-05 10:00:00" (`kits.rs`, `write_tags`), and that was read. A row that arrived from another device is written by the sync receiver from a chrono time (`sync_outbox.rs`) and reads "2026-12-05T10:00:00+00:00"; with a "Z" added that is no date, the comparison with a week ago is false, and the item was left out. On the desktop that was checked on 2026-12-17, all but one of the memory rows carry the second form. Nothing was lost: the row stayed `removed`, and the phone went on offering it. The line was the same in beta 2 and on 17 December.

**Fix (2026-12-17):** `src/utils/storedTime.js` reads both forms, and both windows use it. Tests: `storedTime.test.js`, and one new test in each window's test file, which fails on the old line and passes on the new one. The Rust side of the kits does not read these two dates as times, so nothing was wrong there.

**Not yet seen:** on two devices. Take an item off on the phone, then open the list on the computer: it is under "Taken off the list" with Put back.

### KI-194 — On a computer, the first notice of a new conversation named two buttons only a phone has (found 2026-12-16 in a first start staged on the desktop; fixed the same day)
**Status:** Fixed in the code (2026-12-16; Matt: "the computer gets its own sentence").  
**Affected:** The notice a newcomer sees once, above the first conversation, on Linux and Windows.

The notice said that under the message box "the picture button attaches a photo from your gallery, and the camera takes one". Those two buttons are shown on a phone only. On a computer the paper clip attaches pictures as well as files.

**Fixed.** The sentence about the buttons is chosen by the same test that shows the buttons (`PageIntro.jsx`, `chatIntroButtons`). A computer reads: "Under the box: KB searches your documents, and the paper clip attaches a file or a picture." The phone's sentence is unchanged. Tests: `PageIntro.test.jsx`.

### KI-191 — Ensemble's "Combined answer written by" list was white on white on Linux (Matt, desktop, 2026-12-16; fixed the same day, not yet seen in a build)
**Status:** Fixed in the code (2026-12-16); to be looked at in the next build.  
**Affected:** On Linux, the open list of every dark drop-down that had no rule for its options: Ensemble's "Combined answer written by" and Translate's "To:".

Matt, testing Ensemble: "The drop-down where you select the coordinator model is white on white." The same fault as the containment modes on 2026-11-01. On Linux the system draws the open list: it takes its background from the option rule, which is white by default in `App.css`, and its text color from the select, which is light on a dark select. Each time it was a drop-down added later.

**Fixed.** One class, `dark-select`, gives a dark drop-down a dark list with light text, and every dark drop-down carries it: Ensemble, Translate, the reply voice, a reminder's repeat, and the three in Diet. `selectsReadable.test.js` reads every drop-down in the app and fails for one that has neither a class that colors its list nor plain black on white.

### KI-041 — Two close buttons on desktop modals, one of them closing the sidebar underneath (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Description:** The sidebar's floating toggle was hidden with the HTML `hidden` attribute, which is only UA-stylesheet `display:none`; the button's inline `display:flex` (added when centring the icon for phones) overrode it, so the toggle stayed live under every open modal — a second ✕ that closed the sidebar. The API Keys modal's own ✕ was `position:fixed` to the viewport, which hugs the panel on a phone but floated far to the right of the centered 700 px panel on desktop.
**Fix:** the toggle is conditionally rendered, not `hidden`; the modal's ✕ is sticky inside the panel.

---

## Installation

### KI-022 — Linux install fails to build: ALSA development headers not installed (fixed)
**Status:** Fixed (installer)
**Affected:** Every fresh Linux install (all distributions) from the point desktop Vosk dictation landed
**Description:** `install.sh` never installed ALSA development headers. `cpal` (`Cargo.toml:120`, used for desktop Vosk dictation) depends on `alsa` -> `alsa-sys`, whose build script resolves the `alsa` pkg-config package. Without `libasound2-dev` present, `cargo build` fails during the dependency build and the install aborts.
**Why it went unnoticed:** Development machines already had `libasound2-dev` installed from earlier work, and `.github/workflows/release.yml` already listed it, so both local builds and CI passed while every clean install broke. The failure was only reachable on a machine that had never built audio code before.
**Workaround (for anyone on an affected build):** `sudo apt install libasound2-dev` and re-run `./install.sh`.
**Fix:** Added to all three distribution branches in `install.sh` — `libasound2-dev` (Debian/Ubuntu), `alsa-lib-devel` (Fedora), `alsa-lib` (Arch). Only the Debian case was reported; the Fedora and Arch branches had the same gap and were fixed at the same time.
**Credit:** Reported by a beta tester, who identified the missing package.

---

## Voice & Dictation

### KI-190 — "Hey Zynk" answers the owner's ordinary speech several times a day (Matt, Pixel, 2026-12-16; a first, cautious rule went in the same day, a day measured on the OnePlus and two changes from it, 17 December, not yet heard on a device; still open)

**Seen.** Matt, after a day of ordinary use: "the wake word has fired several times over the last 24 hours when I was speaking and just started recording what I was saying and then answered a question when I wasn't speaking to it. I never said 'Hey Zynk.'"

**What the phone's own logs show** (the wake log and the turn log, 15 December 10:00 to 16 December 10:49; times, scores and fixed wordings only).

| | Count |
|---|---|
| The wake-word model fired | 611 |
| Stopped by the owner's voice profile | 583 |
| Let through, and a turn started | 28 |
| of those, cancelled by a tap on the Z | 8 |
| of those, the words judged "not for it" after the recording | 7 |
| of those, recorded until the 30-second cap | 6 |
| of those, answered aloud and not cancelled | 2 |
| of those, came to nothing, or short with nothing noted | 5 |

It is not new. On each day from 12 to 15 December between 4.4 and 5.7 percent of 330 to 570 firings got through: 15 to 25 turns a day, most of them not meant.

**Why the voice profile does not stop them.** It is the owner's own voice. The profile is a line drawn through the wake-word model's own features, taught on the owner's real wakes against other sounds, and speech of the owner's that the wake-word model already took for the phrase lies close to the real ones. The 28 scored from 0.50 to 0.98. A higher line does not part them: at 0.80, 11 of the 28 still pass, and at 0.90, 6; and a higher line stops the owner at a distance (KI-103).

**Two gaps in what it learns.** A wake the owner cancels, or whose words the app judges not for it, teaches nothing when the profile scored it 0.80 or more (`emptyTurnFilesFalse`, the rule that protects a real wake after which nothing was said): the mistakes it is surest of are the ones it never hears about. And a clip the app files as not the owner is looked at a second time and let go if it sounds like the owner (`secondLook`), which the owner's own speech always does.

**What each one costs.** A turn that starts opens the microphone to the dictation in use. With a cloud dictation, what is being said goes to that provider until the turn ends, and the text then goes to the model for the check of whether it was meant for it.

**A first rule, the same day (2026-12-16).** A real wake comes after a pause; the same sounds inside a sentence do not. A detection that passed the voice profile is now ignored when it lies in the middle of talking: the phrase ended an unbroken stretch of sound longer than 1.6 s, and more than half of the 1.6 s lead-in had sound (`WakeVerifierTrainer.midSpeech`, by loudness against the clip's own quietest tenth). On the labeled clips of three phones kept on the desktop this refuses 3 of 117 real wakes, 8 of the 19 newest false ones and 1 of 40 older false ones. So it is expected to stop something like four in ten of these, not all, and to turn away about one real wake in forty; said again after a moment's pause, that one is heard. It is not applied while the phone itself is playing or a timer rings, since that sound is not the owner talking, and not while the voice is being taught. An ignored clip is kept unlabeled among the newest twenty and teaches the profile nothing.

**Fitted to each phone (Matt, the same day: "the microphones are different on every phone, you should be trying to code this in a way that adapts to different devices").** The measure is taken against each clip's own quiet level, so a near voice and a far one read alike. The line itself is fitted on each phone to its own real wakes, the clips its voice profile is taught on (`midSpeechLineFor`): it starts 1.1 s above how long a real wake reads there, never under 1.6 s, and moves out until it would have refused no more than one in ten of them. The rule is not used on a phone that holds fewer than ten real clips as sound, or where real wakes do not read as a short phrase after quiet (a median run over 1.2 s, or sound in more than 0.3 of the lead-in): such a microphone treats quiet or speech differently, and the measure does not read it. The line is fitted at each start of the listener and after each training of the profile, and the wake log says which one is in use ("Mid-speech line on this phone"). The three clip sets all fit the general line: a real wake reads as 0.34 to 0.42 s of sound with nothing before it.

**A day on the OnePlus with the rule on** (16 December 11:39 to 17 December 07:27, 19.8 hours; times, scores and fixed wordings only).

| | Count |
|---|---|
| The wake-word model fired | 573 |
| Stopped by the owner's voice profile | 524 |
| Stopped by the pause rule | 8 |
| Let through, and a turn started | 41 |
| of those, meant: answered aloud, a voice command done, or an answer the owner stopped with a tap | 11 |
| of those, the words judged "not for it" | 10 |
| of those, nothing transcribed | 9 |
| of those, tapped away on the Z while it was still listening | 7 |
| of those, short with nothing noted | 4 |

The rule cost no real wake that day: none of its 8 refusals was followed by an accepted wake within 20 seconds, and each read as 1.8 to 2.6 s of unbroken sound. It stopped fewer of the wakes nobody meant than the four in ten the stored clips suggested: 8, against 26 that still started a turn. Most of those 26 look like a real wake to the measure, a short sound after a pause. The 11 meant ones read as 0.38 to 0.50 s of sound; 12 of the 26 read as more than 0.6 s, none of them as long as the 1.6 s the rule asked for, and 9 of those 12 had sound in half or less of the lead-in, so a shorter line that still asked about the lead-in would have stopped only 3. The profile's scores do not part them: the meant ones 0.73 to 0.99, the others 0.51 to 0.99. The seven wakes tapped away were all tapped within five seconds, and four of them had scored 0.80 or more and so taught the profile nothing, the first of the two gaps above; the other three were filed as the app's guess, which the second look lets go.

**Two changes on 17 December (Matt: "Yes, definitely implement a wake you cancel with a tap always teaches the profile. I thought that had been happening"; not yet heard on a device).**

- *A wake tapped away teaches.* A tap on the Z while the phone is still listening is the owner's own word that the wake was not meant. The clip is filed as not the owner whatever the profile scored it, and the trainer takes it at its word, as it does a No on "Was that you?": no second look, and kept longest (`WakeVerifierTrainer.clipVerdict`, the label `false said by a tap on the Z`). Only in the turn the wake itself opened, so a tap after the assistant gesture labels nothing. A tap that stops an answer is no such word: that wake was meant, and its label stays. A wake the owner really said and then tapped away within seconds is filed wrongly by this; it is rare beside the wakes nobody meant, and it is what the owner expected the tap to mean.
- *The line is the run alone, at 0.6 s.* A detection is ignored when the phrase ended more than 0.6 s of unbroken sound; the lead-in is no longer asked about. On the day above that stops 12 of the 26 and none of the 11. Each phone still fits the line to its own real wakes: never under its median real wake plus 0.15 s, moved out 0.2 s at a time until no more than one in ten of them would be refused, and unused where they are too few or do not read as a short phrase after quiet. On the OnePlus 7 of 70 stored real wakes read longer than 0.6 s, exactly one in ten, so the line holds there and about one real wake in ten has to be said again. On the three clip sets kept on the desktop the line fits itself to 0.8 s twice and 1.0 s once. The cost is counted from now on: a wake that passes within 20 seconds of an ignored one leaves the line "A wake passed ... after one ignored as in the middle of talking" in the wake log.

What this leaves open: a wake the app itself judges "not for it", or that comes to nothing, still teaches nothing when the profile scored it 0.80 or more (6 of the 19 such turns that day; the other 13 were filed as the app's guess, which the second look can let go); and a real wake that the line refuses never becomes one of the stored real wakes the line is fitted to, so the fit cannot see its own cost and the log line has to. 98 Kotlin unit tests.

**Still measured, still open.** Every detection carries `run=`, `pause=` and `lead=` on the "Wake word detected!" line, a refusal by the rule is written as "Detection ignored: in the middle of talking", and once per start the measure of every clip stored on the phone is written. To decide from the owner's own numbers: where the line belongs, and how many real wakes it turned away (a refusal followed within seconds by an accepted wake). The two gaps in what the profile learns are not closed by this. The tour of "Hey Zynk" does not mention the pause yet; that waits until the line is settled. 90 Kotlin unit tests.

---

### KI-166 — With the phone's own model almost nothing said after "Hey Zynk" was answered (measured on the desktop, 2026-12-09; fixed that night on Matt's decision: a question or a request is answered, a remark after a reply is not; not yet heard on a phone); and a "not for me" verdict was spoken as the words "no query" (heard by Matt on the Pixel; fixed 2026-12-09, not yet heard on a device)

Two things found while measuring for KI-164. The first has not been seen on a phone: the Pixel's voice turns use a cloud model. The second is what Matt heard at 2:33 and 2:34 PM that day.

**1. The phone's own model stays silent on nearly everything said by voice.** Hands-free text goes to the model with a note that it may be a television or other people talking, and to reply `NO_QUERY` unless it is plainly a question or a request (`voice_prefs::HANDS_FREE_NOTE`). Measured with 38 made-up cases (`labs/reply_bench/cases_handsfree.json`; `docs/BENCHMARKS.md` 5d), three runs each, on the model file the phone uses, run on the desktop. Of 21 things that deserved an answer (a correction or a clarification after an answer, plain questions, "tell me a joke", a sentence for a kit that is on) it answered 2 in one measurement and 4 in another; "How many ounces are in a pound?" got `NO_QUERY`. Typed, with no note, it answered all 21. It stayed silent on all 17 broadcast and room-talk lines. No wording changed this usefully: four rewordings of the sentence about statements reached 3 or 4 of 21, and shorter notes traded one failure for the other (13 of 21 answered with 7 of 17 kept silent; 17 of 21 with none of the 17; with no verdict asked for at all, 20 of 21 and none of the 17). A model of this size does not make that judgment from a note. The cloud model the Pixel uses answered all 21 of these and stayed silent on 15 of the 17 with the note as it was. In the evening the set grew to 63 cases and the note's sentence about statements was changed for the cloud model's sake (KI-164): the phone's model answered 3 of 37 before and 3 of 37 after, and stayed silent on 26 of 26 before and 24 of 26 after. What the app does by itself is not affected: timers and alarms, the time and the date, the weather, "we're out of milk", a reminder, the food log's own sentences.

**Fixed for questions and requests (2026-12-09, late).** The cost was put to Matt first: the app can tell a question or a request by its shape, but a remark that follows on from a reply ("no, I meant soft boiled") cannot be told from a line of television, so either such remarks are answered and so is the television, or neither. Matt: "if we have to pick between the two, it's more important to preserve the ability to ask a question than the integrity of a conversation ... when you're using Hey Zynk with the local model, you can ask a question, but you can't really hold a conversation. You should open the dialogue and use the dictation button for that."

So with a model on the device the app decides, and the model is only asked to answer (`voice_prefs::device_answers`, `kits::heard_statement`, the block before the safety check in `commands/chat.rs`). Sent to the model: a question (a question mark from the speech engine, or an opening asking word), a request (an opening telling word, "remember" among them, or "I need", "I want", "let's" and their like), and a sentence that a kit which is on acts on, in the speaker's own words with a food in it ("we're out of milk", "I had two eggs for breakfast", "I made chili last night"). Kept from the model, with the close tone and nothing said: everything else, and anything with a broadcast phrase in it ("stay tuned", "after the break") or opening the way people speak to each other ("are you kidding", "what were you thinking"). What is sent goes as the words alone, exactly as if typed: three wordings were tried on the 22 cases the app sends, three runs each. A shorter note that asked for no verdict: 16 of 22 answered properly, the rest read the note back or answered something not asked. One short line: 20. No note: 22. A cloud model gets the note as before, byte for byte.

Measured the same way as above, the set now 81 spoken cases (`docs/BENCHMARKS.md` 5d):

| On the phone's model file, three runs a case | Answered, of the 50 a cloud model answers | Left alone, of 31 broadcast and room lines |
|---|---|---|
| Before: the whole note goes to the model | 4 (3 in an earlier run) | 31 (30 in the earlier run) |
| After: the app decides, the words go alone | 22 of the 22 sent; the other 28 silent by the decision | 31 |

**What this gives up, said in the app.** The 28 are remarks that follow a reply: a correction, a clarification, a comment, an answer to a question Zynkbot asked. With the phone's own model they get the close tone and no reply. The Voice page says so in its "How It Works" list while that model is chosen, and the Android guide's section 5 says to put it as a question or to open Zynkbot and use the microphone button, where nothing is refused.

**What slips through.** A question on the television shaped like one for Zynkbot is sent and answered: "have you been injured in an accident that wasn't your fault", "do you want fries with that", "tell me you didn't just say that to her" (written down in `voice_prefs::device_tests::what_slips_through_is_written_down`). The wake word and the voice check stand in front of this, as before.

**A wake clip is labeled as before.** A turn the app keeps from the model ends as a model's own verdict did: the clip is filed as not the owner's unless the voice check was sure (read in `NativeVoiceAnswerer.kt`; no Kotlin was changed).

Not yet heard on a phone: the Pixel's voice turns use a cloud model, so this is tried by choosing the phone's own model first.

**2. The verdict is spoken.** When a model replies `NO_QUERY` the answerer drops the text (`SentenceSpeaker.discard`) and then calls `finish` with the whole reply, and `finish`, finding nothing spoken and nothing waiting, takes the reply back and speaks it: the words "no query". This is read in the code (`NativeVoiceAnswerer.kt`) and it agrees with what Matt has reported twice ("it just responded, no query", 2026-12-06; "it just said no query", 2026-12-09), and with the wake log of 2026-12-09, where each of his two refused turns runs one second on after the verdict. The Android guide says such a turn ends with the close tone and nothing spoken. It is left as it is for now: the words do tell the person that the phone heard them. The record built for KI-163 writes what was handed to the speech engine after such a verdict, so the next one settles it. In the same measurement the phone's model sometimes wrote the verdict in words, "No query.", which the phone does not take for the verdict at all: it is read aloud and kept as a turn in the thread.

**Fixed (2026-12-09).** Matt: "Should we get rid of the no query? At this point, it's kind of annoying. Does it serve a purpose, or should it just go silent?" It served none: it was the fault above, not a design. `finish` no longer takes back a reply that was dropped, and never takes the verdict (`SpokenReply.atFinish`, five unit tests). Two holes beside it are closed as well. A reply that opened with the verdict and carried on ("NO_QUERY. This reads like a broadcast.") was long enough to be taken for a sentence and spoken while the reply was still arriving; the speaker now drops a reply that opens with the verdict. And the verdict written in words, "No query.", is taken for the verdict on a hands-free turn: nothing is said and no turn is kept (`voice_prefs::settled_verdict`, three tests). After the "sent" tone such a turn is now silent, as the Android guide's section 5 says. The record built for KI-163 still writes one line for such a turn, and it should now show nothing handed to the speech engine.

**Nothing here waits on Matt now.** Part 1 was decided and built the same night (above). Found while measuring it and filed apart: what the phone's model says when asked what is on the grocery list (KI-171).

### KI-164 — A clarifying statement after "Hey Zynk" got "no query", twice; and six other spoken turns were dropped before any model saw them (Matt, Pixel, 2026-12-09; both fixed the same day, neither fix seen on a device yet)

Matt: "I asked a question and it gave an answer, and then ... the next time I said, hey, Zinc, I made a statement that was clarifying because it got something wrong, and it just said no query. Did that twice." He took it for the model refusing a statement and asked for a change to the hands-free wording. He was right. This entry first said otherwise, and what it said is kept below under "What was wrong here".

**What he heard, from the timing in the phone's wake log.** At 2:33 and 2:34 PM two turns of 19 and 20 seconds of speech were put to the cloud model. Each came back 4.6 and 5.1 seconds later with the verdict that the words were not for it, and each turn then ran one second more, the time it takes the phone to say the words "no query" (KI-166, part 2). A question of 7 seconds between the two was answered. The words of those two turns are not kept anywhere: a turn with that verdict is not stored.

**Why the model refused.** The hands-free note told it so: "Statements, opinions, narration, arguments ... are NO_QUERY even when they are fluent and emotional. If in doubt, NO_QUERY." The note was written for television lines, and nothing in it said that a statement carrying on the conversation is for the assistant.

**Fix 1, the wording (`voice_prefs::HANDS_FREE_NOTE`, 2026-12-09, evening).** The sentence now reads: "Reply with exactly NO_QUERY and nothing else unless the text is plainly a question or a request addressed to an assistant, or it follows on from your last reply above: a correction, a clarification, a comment on it, or an answer to what you asked. Other statements, opinions, narration, arguments, news, dialogue, anything that reads like a broadcast, and anything said to another person are NO_QUERY even when they are fluent and emotional. If in doubt, NO_QUERY." Measured on the cloud model the Pixel uses, 63 made-up cases, three runs each (`docs/BENCHMARKS.md` 5d): of 37 that deserve an answer it answered 34 before and 37 after (104 and 111 of 111 runs); of 26 broadcast and room-talk lines it stayed silent on 22 before and 23 after (68 and 71 of 78 runs). "Anything said to another person" is there because the clause about following on, by itself, made the model answer a quarrel in the room that came right after a reply (0 of 3 runs silent; 2 of 3 with those words). On the phone's own model the change does nothing either way: 3 of 37 answered before and after (KI-166).

**What was wrong here.** The first measurement had 38 cases, and its follow-on statements were 2 to 15 words long: "No, I meant soft boiled." The cloud model answered all of them, so this entry said "Not the wording", and the wording was left alone. Long corrections (23 to 57 words) were answered as well, 30 of 30 runs. What brought the refusal back was an opinion or a comment that carries on from the last answer, the way a person talks: refused in 7 of 18 runs. A bench of short, tidy sentences had measured something he did not say.

**A second fault, found in the log while looking for the first: turns dropped before any model saw them.** Five wakes that the voice profile accepted that afternoon (3:58:09, 3:58:26, 4:03:00, 4:17:04 and 4:22:58 PM), and a sixth at 5:49:48 PM, never reached a model. In each the phone listened for the whole 8 seconds it allows for speech to start, and then closed the turn with nothing: no words, no model call, no turn in the thread. In every answered turn a model call follows about a second after listening ends. The first two come straight after the answers of 3:56 and 3:57 PM. For the fifth the detailed lines survive: "Whisper dictation ended (speech ended) after 8324 ms: 0 KB, live stream", while OpenAI's transcription service, which was being sent the same sound, had signalled that speech started one second in.

**Why.** With the OpenAI dictation engine two things listen at once: the phone's own detector (`OpenAiDictation.Endpointer`), which decides from loudness where speech starts and ends, and the live stream to OpenAI, which writes the words. The phone's detector needs two chunks in a row above 120 (16-bit RMS, about -49 dBFS) or two and a half times the room's noise. On those five turns the wake word itself measured -46 to -49 dBFS at the microphone: a voice from across the room, at or under that line. The answered turns of the day ran from -38 to -52, so it is a marginal thing and not a clean cut by loudness. With no start heard in 8 seconds the detector returns an empty clip, and `Dictation.finish` then dropped the live stream without asking it for the words it had.

**Fix 2, the dropped turns (2026-12-09).** The service's own speech detector now counts. `OpenAiRealtime` passes on its `input_audio_buffer.speech_started` and `speech_stopped`, which until now were logged once as "not handled". When it hears speech and the phone's detector has not, the phone starts on its word (`Endpointer.startNow`), keeping the half second from before. The phone's detector cannot end such a turn, since it hears only quiet, so the service ends it too (`OpenAiDictation.ServiceEar`): the turn is over when the service has said the speech stopped and has words for it. A cough, or a line from a television, that the service takes for speech and has no words for ends nothing: listening goes on, and with still no words when the 8 seconds are used up the turn closes as nothing said, as it did before. If the live stream fails, the phone's own rule decides again and the clip is uploaded as before. When only the service heard speech and it gives no words, the clip is not uploaded for a second opinion, which on room noise comes back as made-up words. A turn the phone's detector starts by itself is unchanged, and so is the mic button. Tests: `EndpointerTest` (12), `OpenAiRealtimeTest`.

**What it may cost.** Sound too quiet for the phone's detector was also, by accident, a filter: a quiet television after a false wake was dropped the same way. Such a line can now be written down and put to the model, which is told to stay silent on it. The voice profile comes first either way.

**The whole afternoon, so the two faults are not mistaken for more.** From 1 PM to 6 PM the voice profile accepted 42 wakes. 20 were answered. 3 got the verdict (2:33, 2:34 and 4:25 PM). 6 were dropped after the 8 seconds, as above. 11 ended within two and a half seconds with nothing following: for the six of them where the log has the line, the turn is marked as come to nothing before listening ends, which only a tap on the Z does, and they fall in the minutes he was trying to bring up "Was that you?" (seven between 2:22 and 2:23 PM) and just before the last three wakes of the ten-wake test (two at 3:39 PM). 2 more ended at once while the model was being asked, 1.8 and 2.5 seconds in, which is also what a tap looks like and cannot be told from the log alone.

**So that the next one can be told at a glance (2026-12-09, evening).** A tap on the Z, a transcript turned away for its length, where the phone's detector heard speech start, and why listening ended are now written into the wake log, the file a problem report carries. Until now they went only to the phone's system log, which holds a few minutes. No words are in any of them.

**The first evening on the Pixel (build 8e92dd0, installed 7:03 PM).** At 7:05 PM a turn ran as it should: speech from 0.9 s, silence at 7.0 s, one sentence spoken for 6.1 s. At 7:11 PM the second fix was seen at work: the wake was quiet (-51 dBFS, the voice profile's score 0.554), the phone's own detector registered nothing (its noise floor read 13, against 165 six minutes earlier), and the turn was kept because the transcription service reported speech at 0.6 s. Listening ended at 3.8 s on "speech ended", and the turn closed 3.2 s later with no line saying how: no spoken answer, no verdict, no rejected transcript, no tap. Reading the code, the endings that wrote nothing to the wake log were a transcript with no words, a timer or alarm command the phone carries out itself, and a turn closed while the phone is only answering questions. All three now write a line ("Nothing transcribed: the turn closes without asking a model", "Voice command ...: done", "Strict mode: ..."); in the code since 2026-12-09 evening, not in a build yet. Which of the three it was at 7:11 PM was not in the log. It was most likely a ten-minute timer, set and confirmed aloud: the confirmation began at 7:11:23.46 PM, and at 7:21:23.49 PM, ten minutes later to within a tenth of a second, the phone began a turn of its own with no wake word and spoke for 2.3 seconds, as it does when a timer ends. Two later turns of the same shape, at 7:28 and 7:39 PM, were caught by a capture that by then kept those lines, as "Voice command Timer: done" and "Voice command CheckTimer: done". If so, the 7:11 PM command was carried out only because of the second fix: the phone's own detector never registered the voice. Not confirmed with Matt.

**Not established:** what the phone did aloud on the six dropped turns. A turn with nothing heard closes without speech, and with the close tone only if that is switched on.

### KI-163 — Two spoken answers were shown in the app and not heard (Matt, Pixel, 2026-12-09; open, cause not found; what the speech engine does is now written down)

Matt: "twice in a row, ZyncBot didn't respond out loud to a question, but printed it in the app." The two turns (3:56 and 3:57 PM) were heard, put to the model and answered, and the answers are in the thread. They lasted 36.6 and 20.8 seconds after listening ended, which fits an answer being spoken and fits an engine that never finishes. Nothing on record says which: until now the answerer wrote no line about what the speech engine did.

**Built (2026-12-09; `SpeechRecord`, `NativeVoiceAnswerer.outputState`).** For every spoken answer the phone writes one line to its own log file, the one a problem report carries: how many sentences were handed to the speech engine, how many it began and finished, any error codes, how many seconds of sound the engine made and at what peak level, how long after the answer began the first sound came, and the state of the phone's sound before and after (the media volume, where media sound is going, such as the phone's speaker or Bluetooth, the audio mode, and whether something else was playing). There are no words in the line. An answer for which the engine made no sound at all gets a warning line of its own. So the next silent answer says whether the engine made no sound, or made sound that went somewhere else or was played at volume zero.

**To catch it:** send "Report a problem" soon after an answer that is shown and not heard.

### KI-107 — Send did not end a running dictation; text already sent or deleted came back into the box, and the thread header's "Copy" button copied the whole thread (fixed on `v1`, 2026-11-08; Send confirmed on the Pixel 2026-11-09)
**Status:** Fixed on `v1` 2026-11-08; confirmed on the Pixel 2026-11-09 (Matt dictated a sentence, pressed Send before any of it had appeared, and the whole sentence was sent and answered). Reported by Matt 2026-11-08 from the Pixel as two things: Send does not stop the recording, and copying from the box "frequently" gives text he had already deleted, while the "copy button in the conversation window" copies the whole thread.  
**Affected:** Every device with live dictation (Android since the 2026-10-20 rebuild, the desktop with Vosk or OpenAI dictation). The label applies everywhere.  
**Description:** Live dictation shows the words recognized so far at the cursor, between the text that was before and after the cursor when the recording started; those two pieces are fixed for the recording. Send knew nothing about the recording: the message went and the box emptied, but the microphone stayed on, and every live update after that put `before + words + after` back into the box, so text the user had just sent or deleted kept returning, and the box's Copy button copied it. The whole-thread copy is a separate thing: the button in the thread header was labeled "Copy" with the explanation ("Copy the whole conversation") only in a hover tooltip, which a phone never shows, so on a phone it looked like a copy of the message in view.  
**Fix:** Send ends a running dictation and waits for its final transcript, which goes in place of the live words: what was said before Send but had not reached the screen yet is sent too, nothing is cut off (the first version the same day dropped the recording's remaining words; Matt: late words must still appear). If the recording gives nothing back, the words shown go as they are. The microphone is released (`finishRecording` on the voice button), live words that still arrive from the ending recording are not applied to the box, and a second Send during the wait is ignored. The thread header's whole-conversation copy button is removed (Matt, 2026-11-08): each message already has its own Copy button under it, which copies that message alone, and that is the only copy wanted there. Not changed: editing the box by hand while a recording is running still loses the edit at the next live update, since the surrounding text is fixed for the recording; stop first, then edit.

---

### KI-103 — The owner-voice check lets some television voices through; an answered TV question is saved into the open thread and counted as a real "Hey Zynk"
**Status:** Open; the training side fixed 2026-10-31 (an answered turn is a training positive only when the owner check scored at least 0.80; clock commands count at any score; the rest are left out of training). The owner check itself still passes some TV voices.  
**Affected:** Phones with Hey Zynk on in a room with a television or radio  
**Description:** In 95 minutes with the TV on, the wake-word model fired 26 times. The owner-voice check stopped 20 and passed 6 (scores 0.56–0.90 against the 0.50 line). Each pass opened a session and sent the next sentence of the broadcast to the model with the hands-free instruction. Two broadcast fragments were correctly answered with NO_QUERY, but a bare "How are you?" (23:44, user asleep) and "Are you deaf?" (07:32) were answered aloud and written into the user's current thread as ordinary turns. Because an answered turn is labeled a real wake for the on-device profile trainer (WakeVerifierTrainer.kt), those two TV voices also became positive training examples.  
**Impact:** Medium — wrong answers spoken into an empty room, a cloud call per pass, lines in the wrong thread, and a profile that slowly learns the TV. Raising the 0.50 line blocks the owner at a distance (September measurements); the fix is in the verifier and the labeling rule, not the threshold.

---

### KI-104 — A hands-free line arrived on other devices marked as typed (fixed 2026-10-31)
**Status:** Fixed on `local-model`  
**Affected:** Every synced thread with wake-word turns  
**Description:** The synced message row did not carry `input_mode`, so a line saved as `hands_free` on the phone was inserted as `typed` on every other device. Fixed by sending the column; a peer on an older build leaves the receiver's value alone.  
**Impact:** Low — the thread read the same; only the label was wrong, which matters for anything that treats wake-word turns differently.

---

### KI-019 — No offline dictation on Windows; Vosk is compiled out rather than unavailable (fixed)
**Status:** Fixed on `voice`; verified on Windows 2026-09-11 — the four gates below are widened, `build.rs` emits the Windows link-search, MSVC accepted the MinGW import library (the predicted CRT mismatch surfaces only as `LNK4098`, a warning), the NSIS bundle carries the four DLLs and the Vosk model next to `app.exe`, and Vosk and Whisper dictation were both confirmed at runtime. The offline-first guarantee now holds on Windows. KI-020 remains.  
**Affected (before the fix):** All Windows users — dictation required an OpenAI API key and a network round-trip. Verified again 2026-09-13 from the CI-built installer on the laptop: mic-button dictation works offline with no key.  
**Description:** Vosk works on Windows — alphacep ships a prebuilt `vosk-win64-0.3.45` SDK containing `libvosk.lib` and `libvosk.dll`. Windows support is partly wired already: `install.bat` downloads that SDK into `zynkbot_rust/src-tauri/lib/vosk/`, and `START_ZYNKBOT.bat` adds that directory to `PATH` when `libvosk.dll` is present. The feature is nevertheless unreachable on Windows because four separate gates compile it out:

1. `Cargo.toml` — `vosk = "0.3"` sits under `[target.'cfg(target_os = "linux")'.dependencies]`, so the crate is never built on Windows.
2. `build.rs` — every Vosk linker flag is inside `#[cfg(target_os = "linux")]`.
3. `lib.rs` — `mod vosk_desktop;` is declared under `#[cfg(target_os = "linux")]`.
4. `lib.rs` — `start_vosk_recording` / `stop_vosk_recording` return an error stub for `cfg(not(any(target_os = "android", target_os = "linux")))`.

The `build.rs` comment records the motive: *"gate all Vosk linker flags to Linux so the Windows build doesn't try to find a non-existent libvosk.lib."* That resolved a link error by disabling the feature rather than supplying the library, and the disablement was never revisited once `install.bat` began downloading the SDK.

**Two supporting defects found while investigating:**

- ~~**`install.bat` extracts only 2 of the 5 required files.**~~ Fixed: the extract step now copies `libvosk.lib`, `libvosk.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll` and `libgcc_s_seh-1.dll` (checked 2026-09-09). Still open for the *installer*: the NSIS/MSI package must carry the four DLLs next to `app.exe`; `tauri.windows.conf.json` now lists them as resources (2026-09-09, unverified until a Windows build runs).
- **The Vosk download has no retry and fails quietly.** A failure prints a single `[WARNING]` line in the middle of a long install log and installation continues, so a Windows user ends up with no offline dictation and no clear indication why.

**Workaround:** None on Windows. Dictation falls back to OpenAI Whisper (cloud), which requires an API key and network access.  
**Fix target:** v1.0. Widen the four gates to `cfg(any(target_os = "linux", target_os = "windows"))`, add a Windows branch in `build.rs` emitting `cargo:rustc-link-search=native=<manifest>/lib/vosk`, and extract all five SDK files in `install.bat`. No `find_model_dir()` change is needed for source builds — its fourth candidate, `<CARGO_MANIFEST_DIR>/gen/android/app/src/main/assets/vosk-model`, already resolves to the model bundled in the repo.  
**Open risk:** `libvosk.lib` is a MinGW-produced import library and Zynkbot's Windows build is MSVC. This normally links for a plain C API such as Vosk's, but it is unverified. If MSVC rejects the import library, the fallback is runtime `LoadLibrary` binding of `libvosk.dll` instead of link-time binding — a materially larger change.  
**Related:** Packaged (non-source) builds cannot locate the Vosk model at all, because `find_model_dir()` depends on `CARGO_MANIFEST_DIR`, which is baked in at compile time. This affects Linux `.deb`/AppImage builds as much as Windows and is tracked separately as part of packaging work.

---

### KI-020 — Enabling Vosk on Windows makes the Vosk SDK a hard build requirement, with no fallback
**Status:** Open — introduced by the KI-019 fix; decide before v1.0  
**Affected:** Windows users who build without running `install.bat` first, or whose Vosk SDK download failed  
**Description:** Un-gating Vosk for Windows (KI-019) adds `cargo:rustc-link-search=native=<manifest>/lib/vosk` in `build.rs` and makes `vosk = "0.3"` a Windows dependency. `lib/vosk/libvosk.lib` therefore becomes a **link-time requirement** on Windows. That file is not committed — the SDK is ~66 MB — so it only exists if `install.bat` downloaded it.

`START_ZYNKBOT.bat` compiles on first launch and does **not** download the SDK; it only prepends `lib\vosk` to `PATH` when `libvosk.dll` already exists. So a user who goes straight to the launcher, or whose earlier Vosk download failed, gets a linker error naming `libvosk.lib` with nothing to indicate that a missing optional SDK is the cause. Before KI-019 this could not happen, because the Windows build ignored Vosk entirely.

**Options:**
1. **Download the SDK from `START_ZYNKBOT.bat` too** when `libvosk.lib` is absent, mirroring how the launcher already auto-detects CUDA. Makes the build self-healing and keeps dictation on by default. *Preferred.*
2. Document `install.bat` as mandatory on Windows and leave the launcher alone. Cheapest, but the failure mode stays cryptic.
3. Put Windows Vosk behind an opt-in cargo feature, so a default Windows build never breaks. Safest for the build, but offline dictation is then off by default, which defeats the purpose of KI-019.

**Fix target:** Pick one before v1.0. Option 1 is the recommendation; the launcher already has the conditional `PATH` plumbing to hang it off.

---

### KI-023 — Wake-word command is captured but not dispatched until the app is foregrounded (fixed)
**Status:** Fixed on `voice` (build19–29) — hands-free turns are answered natively by `ZynkAssistantSession` / `NativeVoiceAnswerer` and joined to the current thread; the app no longer needs to be foregrounded
**Affected:** Android, "Hey Zynk" while the app is backgrounded (observed on Pixel 10 Pro XL, 2026-09-01)
**Description:** Saying "Hey Zynk" while the app is not in the foreground works up to a point — the wake word triggers, dictation runs, and the spoken text is captured correctly. But the message is never sent and no answer is produced. Opening the app causes the queued message to send immediately and Zynkbot to respond, which shows the transcript survived and only the dispatch was deferred.
**Why this matters:** Hands-free use is the entire point of the wake word. Having to open the app to complete the request removes the feature's reason to exist.
**Fix target:** The transcript reaches the JS layer but the send path appears to depend on foreground state — likely a suspended timer, a paused WebView, or a send that is queued behind a UI effect that does not run while backgrounded. Dispatch needs to complete from the background service path rather than waiting for the WebView to resume.
**Impact:** Wake word is demo-only until this is fixed. Screen-off wake word (the separate work in progress) cannot be validated end-to-end while this is outstanding, because a successful screen-off detection would hit the same wall.

---

### KI-024 — Wake word from the Android home screen only shows a popup of the transcript, nothing is sent (fixed)
**Status:** Fixed on `voice` — same fix as KI-023, verified on the OnePlus 12R home screen
**Affected:** Android, wake word triggered from the launcher/home screen (observed on OnePlus 12R, 2026-09-01)
**Description:** Triggering "Hey Zynk" from the home screen produces a popup containing the dictated text and nothing further. No message is sent, and no response is generated or spoken.
**Relationship to KI-023:** Both are failures of the same step — a captured transcript that never reaches the send path. Filed separately because the observable behavior differs (silent queue versus a visible popup that leads nowhere), and it is not yet confirmed they share one cause. Fixing KI-023 should be verified against this case explicitly rather than assumed to cover it.
**Fix target:** Determine whether the popup is the full-screen-intent notification path or a separate toast, then route it into the same dispatch fix as KI-023.

---

### KI-076 — A wake clip can carry both a `.real` and a `.false` label (fixed in 0.9.6-beta5, 2026-10-27)
**Status:** Fixed in 0.9.6-beta5 (2026-10-27). `labelLastClip()` deletes the opposite label before writing one, so the last report wins (`WakeWordService.kt`). The label is also decided in one place now: a spoken answer (`NativeVoiceAnswerer`, only after the speaker actually spoke) or an executed clock command (`ZynkAssistantSession`) is real; a "not a request" verdict and every other outcome is false. Clips labeled before 2026-10-20 cannot be sorted afterwards, so the first training run of this build deletes every clip, the on-phone profile and its state file, once, and writes the marker file `wake-word-models/labels_v2` so it never runs again (`WakeVerifierTrainer.resetMislabelledSetOnce`); collection starts over. Was: open, blocking retraining of the personal wake-word verifier.
**Affected:** Every phone collecting wake-word clips. 27 of the 87 clips in the 2026-09-22 set carried both labels; 14 were cleanly real and 6 had no label at all.
**Description:** `WakeWordService.labelLastClip()` writes `<stem>.real` or `<stem>.false` next to the clip but never removes the opposite file. A single trigger can report its outcome more than once as it moves through the session (`ZynkAssistantSession` reports a fruitless outcome, then an answer arrives and `markAnswered()` reports a useful one), so both files end up present and the clip is ambiguous to the trainer.
**Fix:** delete the opposite label when writing one, so the last outcome wins. Two lines. Then decide what to do with the existing ambiguous clips: discard them, or take the later file's timestamp as the answer.

---

## Build

### KI-043 — Windows: the app cannot be rebuilt while it is running
**Status:** Open — developer-facing only
**Affected:** Anyone developing on Windows
**Description:** `build.rs` copies `lib/vosk/libvosk.dll` on every build, and Windows locks a DLL that a running process has loaded, so `cargo build` / `cargo check` fails with `The process cannot access the file because it is being used by another process (os error 32)` while Zynkbot is open — with nothing pointing at the running app as the cause. Linux does not lock loaded libraries, so the same build succeeds there. Hit twice on 2026-09-11.
**Fix target:** skip the copy when the destination is up to date, or write the resources into the bundle directory rather than beside the running executable; at minimum, name the cause in the error.

---

### KI-021 — `import_persona_collection` references a module that does not exist, so `cargo build` always fails (fixed)
**Status:** Fixed — `cargo check --all-targets` is clean on `voice` as of 2026-09-11 (Windows); this entry had gone stale.  
**Affected:** Everyone who runs `install.bat`, on every platform  
**Description:** `src/bin/import_persona_collection.rs:19` calls `app_lib::commands::persona_memory::import_persona_memory_collection(...)`, but there is no `persona_memory` module — `commands/mod.rs` declares 17 modules and that is not among them, and nothing else in the tree defines it. The build fails with:

```
error[E0433]: cannot find `persona_memory` in `commands`
error: could not compile `app` (bin "import_persona_collection") due to 1 previous error
```

**Why it goes unnoticed in normal use:** `START_ZYNKBOT.bat` runs `tauri dev`, which builds only `--bin app` and never touches the broken binary. `install.bat` runs a plain `cargo build`, which builds *all* targets and therefore always hits it. The main application and library compile fine — `app.exe` links successfully — so the failure is limited to this one auxiliary binary.

**User-visible effect:** `install.bat` prints `[WARNING] Build failed - see errors above` and then, a few lines later, `[OK] Installation Complete`. The app does work afterwards, but the installer contradicts itself and the failure looks fatal. A new tester would reasonably conclude the install is broken.

**Fix target:** Three options — add the missing `commands::persona_memory` module (if the persona-collection feature is still intended; note `migrations/0009_persona_memory_collections.sql` exists, suggesting it was started), delete the stale binary, or keep it out of default builds with `required-features` in `Cargo.toml`. Whichever is chosen, `install.bat` should not report both a failed build and a successful installation in the same run.

---

## Chat & Responses

### KI-232 — "Hey Zynk" answered in a whisper, or was not heard, on a phone turned down for a video (fixed; built 2026-12-19, not yet confirmed in use)
**Status:** Fixed in the code. Reported by Matt 2026-12-17 and written that day in a separate session on its own branch; carried into the work branch by hand on 2026-12-19.
**Description:** A spoken hands-free answer plays at the media volume, the same slider as music and videos. A phone whose media volume was last turned down answered in a whisper or not at all. This is one way to the two answers that were shown and not heard (KI-163), and that entry's log line would show it as a low media volume.
**Fix:** `ReplyVolume`: when the first sentence of a hands-free answer is about to be spoken and the media volume is below halfway, it is raised to halfway, and put back when the answer ends. A volume changed during the answer is kept. A wake with no spoken answer changes nothing; the chimes and a timer's spoken line are not raised. The Voice page has a switch, "Raise the volume for spoken answers", on by default. App code only.
**Checked:** by `ReplyVolumeTest` (five tests) and the phone's other unit tests. Not yet built or heard on a phone.

### KI-231 — A locked phone showed the whole app when Zynkbot had been on screen (fixed; confirmed on both phones 2026-12-19)
**Status:** Fixed in the code 2026-12-19. Reported by Mike on 2026-12-01 as issue 37, from a Pixel 9a with GrapheneOS: with the app in the foreground when the phone goes to sleep, "the full app is available without having to unlock the device". Not read until 2026-12-19.
**Affected:** Every Android build from late August 2026 up to and including 0.9.7-beta2, on every phone, with or without "Hey Zynk".
**Description:** The main screen asked Android to show it over the lock screen and to turn the screen on (`setShowWhenLocked(true)`, `setTurnScreenOn(true)` in `MainActivity.onCreate`). The lines were added on 2026-08-25, when a wake with the screen off handed its words to the main screen. Since 2026-11-04 the assistant session answers "Hey Zynk" and nothing opens the main screen over a locked phone, but the lines stayed. So whenever Zynkbot was the app on screen when the phone locked, pressing the power button showed the app itself: conversations and memories could be read, and questions asked, without the PIN.
**Fix:** The lines are gone. A locked phone shows its lock screen. Only the timer's Stop page, which holds one line and a Stop button, shows over the lock screen. "Hey Zynk" on a locked phone is unchanged: it is answered by voice through the assistant session.
**Checked:** by `LockScreenTest`, which reads the sources: only the Stop page may ask to show over the lock screen, in the code and in the manifest. On the OnePlus, Android reported the main screen as shown when locked under the build before this one (`mShowWhenLocked=true` in `dumpsys activity`) and as not shown under the build of the afternoon of 19 December (`false`). The Pixel's Android does not print that field. Matt tried it on both phones the same day: the lock screen showed each time.
**To check on a phone:** open Zynkbot, press the power button, press it again. The lock screen must show, not Zynkbot.

### KI-233 — A dish marked Not again could be suggested again once eight newer dishes had been made (fixed; built 2026-12-19, not yet confirmed in use)
**Status:** Fixed in the code 2026-12-19. Found in the code that day, while a sentence for the Kitchen tour was checked against it: "You can mark a dish Not again. Zynkbot is then told not to suggest it."
**Description:** With the Kitchen kit on, a model is told the eight newest dishes and how each went, and "Never suggest (dish)" for a dish marked Not again. The second part was taken from the same eight. A dish refused nine or more dishes ago was no longer named, so nothing kept a model from suggesting it.
**Fix:** `meals::line` names every dish marked Not again, however long ago. The list of dishes made stays at the eight newest. For a kitchen with eight dishes or fewer, and for one with no older refused dish, the words sent are the same as before, to the letter; the existing test holds that.
**Checked:** by `the_model_is_told_the_last_few_dishes_and_the_note_of_the_one_named`, with a refused dish eleventh in a list. Not yet built.

### KI-230 — On a phone the version number could not be seen in the app (fixed; built 2026-12-19, not yet confirmed in use)
**Status:** Fixed in the code 2026-12-19. Found that day while a test step was checked against the screen ("The version. Tap ... then About"). Matt, of the only way left, Android's own App info page: "that doesn't sound like it should be the only way to display the version. That's not intuitive, is it?"
**Description:** The version is shown in About. About is one of three buttons in the header at the top of the window, and the phone's layout hides the header. System Controls had no About row.
**Fix:** On a phone, System Controls has an About row under "Help and documentation". The row itself says the version, and a tap opens the About page. A computer keeps About at the top of the window. The About page now also says where to write for help (Matt, the same day).
**Checked:** by `App.aboutRow.test.jsx`: at a phone's width the row is there with the version and opens About; at a computer's width it is not. Not yet built or seen on a phone.

### KI-229 — Fix the text returned a dictated message almost word for word, and a text that mentioned Zynkbot took guide passages with it (fixed and measured; built 2026-12-19, not yet confirmed in use)
**Status:** Fixed in the code 2026-12-19. Matt that day, of two messages he had dictated on the desktop and sent through Fix the text with a cloud model: "it was still leaving run-on sentences, and also it left incoherent sentences ... It's supposed to make it a proper sounding message with the minimal alterations possible, not just word for word with the punctuation corrected."
**Description:** Two faults. (1) The editor was told "Fix grammar, spelling and clarity in the text below. Keep the wording, tone, profanity and meaning", and the model did as told: three changes in 222 words, a sentence of 45 words left whole, a spoken "period" left in as a word. (2) From the log: the text mentioned Zynkbot, so the app took it for a question about itself and sent five passages of its own guide to the editor along with it (1,800 tokens in, where the next text took 195). A link in such a text would have had its page read.
**Fix:** (1) A model's instructions, one sentence longer than before (`chat_modes::EDITOR`): "Fix grammar, spelling, punctuation and clarity in the text below, so that it reads as a proper message. The text may have been dictated: split a run-on sentence into sentences, repair a sentence that does not make sense as it stands, and take out what dictation leaves behind: a filler such as "uh", words that were started and then said again, a word said twice, and a punctuation mark that was spoken aloud and came out as a word, such as "comma" or "period". Beyond that keep the writer's wording, tone, profanity and meaning, and add nothing." (2) App code: in Fix the text and Translate no guide passage is added and no linked page is read. There the message is text to work on, which is what the guide already said.
**Measured** on eleven made-up texts, three runs each, the old instruction against the new (`editing_trial`, which now also takes a cloud provider's name):

| | Cloud model, old | Cloud model, new | Model on the device, old | Model on the device, new |
|---|---|---|---|---|
| A run-on of 67 words split into three or more sentences | 1 of 3 | 3 of 3 | 3 of 3 | 3 of 3 |
| Longest sentence left of that run-on, in words | 67, 27, 67 | 19, 19, 19 | 30, 30, 30 | 19, 19, 19 |
| A sentence that does not parse, repaired | 2 of 3 | 3 of 3 | 0 of 3 | 0 of 3 |
| A spoken "period" taken out | 0 of 3 | 3 of 3 | 0 of 3 | 0 of 3 |
| A false start with "uh" taken out | 3 of 3 | 3 of 3 | 0 of 3 | 3 of 3 |
| A "period" that is meant, kept | 3 of 3 | 3 of 3 | 3 of 3 | 3 of 3 |
| Dashes put in that were not said | 6 of 33 replies | 0 of 33 | 0 | 0 |

A request ("remind me to call the plumber") and a question came back as corrected text in every run, on both models, and rough language was kept. A first wording that opened with "changed as little as that allows" was dropped: with it the cloud model left "your" for "you're" and kept the false start in two runs of three. The model on the device still does not repair a broken sentence or take out a spoken "period"; that takes a cloud model.
**Checked:** by `c03c_fix_the_text_sends_the_text_alone_with_no_guide_passage_and_no_page` for the second fault, and by the trial above for the first. Not yet built or seen on a device.

### KI-228 — After "I made it" a dish had no recipe to cook it from again (fixed; confirmed 2026-12-19)
**Status:** Fixed in the code 2026-12-19. Matt, after trying the two buttons under a recipe: "when it says meals you made, how do I, like, do it again? ... It didn't go into recipes or anything."
**Description:** "I made it" entered the dish under Meals you made and kept nothing of the recipe; only "Save recipe" kept it. A dish under Meals you made shows a Recipe link when a saved recipe has its name, so this dish stood there with no link and nothing to cook it from.
**Fix:** "I made it" also keeps the recipe, as Save recipe does, when it is not saved yet and the app could name the dish. The dish then has its Recipe link, which opens the recipe in place. App code only; nothing in a model's instructions changed.
**Checked:** by `I made it keeps the recipe too, and then enters the dish` and two tests beside it. Matt, on a phone the same day, with a recipe he had not saved: it "seems to have worked perfectly".

### KI-227 — "Hey Zynk" took the question after a pause of just over a second (changed; built 2026-12-19, not yet confirmed in use)
**Status:** Changed in the code 2026-12-19. Matt: "The hesitation period when you're speaking ... is too brief. If you even pause to think for a second, it stops." A second person, reading a grocery list aloud slowly, had it sent before the list was done.
**Description:** After "Hey Zynk" a question ended after 1.2 seconds of quiet with OpenAI's speech to text (by the phone's own measure, and the same on OpenAI's side for a voice the phone did not hear start), and 1.5 seconds after the last new word with Vosk.
**Fix:** Two seconds of quiet, and 2.3 seconds after the last new word with Vosk. The mic button is not touched; it has timers of its own, a minute long. OpenAI's service was asked and takes the two-second setting.
**Checked:** by the endpointer's test (a pause of 1.6 seconds does not end the question, two seconds do) and the session's test. Matt, on a phone the same day: with a pause "a little longer than I normally would" the question was taken whole.

### KI-226 — A device removed from the network still listed the other devices, and a device that was off at the time was never told (fixed; built 2026-12-19, not yet confirmed in use)
**Status:** Fixed in the code 2026-12-19. Matt that day removed his OnePlus on the desktop: "on the OnePlus, I'm still showing connected to the Pixel and the laptop. Shouldn't it have removed the OnePlus from the whole network."
**Description:** The removal itself had worked. The desktop told the other two devices, both answered that they would remove the phone, and the phone's own record shows its next requests refused. What was wrong was the removed phone's screen: it took the desktop off its list and kept the other two. Second, found in the code the same day: a device that was off or out of reach when another was removed was not told afterwards. The table for such waiting notices had had no writer since 2026-07-24.
**Fix:** A device that is told it was removed takes every device off its list. A notice that could not be delivered is kept, and sent when that device is next heard from; it is dropped if the removed device has been paired again in the meantime.
**Checked:** by three tests in the sync harness: a removed device lists no devices, a device that was off is told when it is back, and a device paired again is not removed by a notice from before. Not yet built or seen on a device.

### KI-225 — The X on an open conversation in History closed History (fixed; confirmed 2026-12-19)
**Status:** Fixed in the code 2026-12-19. Matt: "if it's the wrong thread and you hit X instead of resume, it takes you back out to the main screen. It should take you back to the conversation history so you can continue looking for the right thread."
**Description:** With a conversation open in History the X at the top closed the whole window, and the search with its results was gone. "Back" at the top left did go back to the list.
**Fix:** While a conversation is open the X closes that conversation, and the list is there again with the search as it was. On the list the X closes History. Its spoken name says which of the two it will do.
**Checked:** by `the X on an open conversation goes back to the results; on the list it closes the window`. Matt, on a phone the same day: "The history fix works."

### KI-224 — After a dish was made, the Kitchen could only be told "Used one" or "Used all of it" (one list of what is left; seen at the phone's screen size, not yet on a device)
**Status:** Changed 2026-12-19. Reported by Matt that day from the OnePlus, after "I made it" under a chili made from ground beef in the freezer: "It didn't give me really an option to say how much ground beef I had used. My options were like 1 or all of it."
**Description:** After a dish is made the Kitchen window asked about each thing its name names, one question at a time: "Did that use up your ground beef?" with "Used one", "Used all of it" and "Some left". Two or three of six could not be said.
**Fix:** Matt's design: "just bring up the counter for how much is in their freezer. And let them deduct the amount", and the things as one list with what to buy again. The box now says "You made (dish). What is left?" and lists every such thing. A thing in the freezer shows the freezer's own number with minus and plus, lowered to what is left; a thing that is not counted has "Used up". Each has "Buy more", which puts it on the Grocery list as running low while some is left and as out when none is (`kit_add_item` takes `left` for that). One "Done" saves all of it. Still only the things the dish's name names: taking a recipe's ingredients out of the kitchen is work for before 1.0.
**Checked:** by the Kitchen window's tests, and seen drawn at the OnePlus's screen size with a dish that names two things.

### KI-223 — A sentence ending "or something" put Something on the Grocery list (fixed in the code, not yet built)
**Status:** Fixed in the code 2026-12-19. Found that day in the OnePlus's record while removing test entries: a Grocery item named Something, added at 11:52.
**Description:** With the Grocery kit on, the app itself adds what a message says the household is out of ("we're out of chicken"), whether or not the model wrote the line. A spoken sentence about something else held "run out of" followed by a thing nobody buys at a grocery and then "or something". The first thing was rightly left out, and "something" was taken for a food.
**Fix:** `kits::things_named` leaves out the vague words: something, anything, nothing, whatever, somewhere, anywhere. "We're out of milk or something" still adds milk. Nothing in a model's instructions changed.
**Checked:** by `what_a_message_says_we_are_out_of`. Not yet built or seen on a device.

### KI-222 — "I used a pound of hamburger in the freezer" was answered "noted" and the freezer kept its count (open, a known limit, left as it is)
**Status:** Open, 2026-12-19. Reported by Matt that morning from the OnePlus, by "Hey Zynk", with a cloud model.
**Description:** The app takes a thing off the freezer's list itself when a message says it came from or out of the freezer ("I took a chili out of the freezer", "I pulled a pound of hamburger from the freezer"). "I used a pound of hamburger in the freezer" does not say that, so it went to the model with the Kitchen kit's lines, and the reply said it was noted while no list changed.
**Decision:** left as it is (Matt: "it's fine for people to have to do that manually", and what a cooked dish used belongs to the later work on taking a recipe's ingredients out of the kitchen). The count can be changed in the Kitchen window's Freezer section.

### KI-221 — The model on the device gave poor cooking advice with the Kitchen kit, and nothing said to expect that (a note added; seen on the OnePlus by Matt, 2026-12-19)
**Status:** Changed 2026-12-19. Seen by Matt that morning on the OnePlus with the phone's own model: asked what to make for dinner, it suggested a sports drink from the kitchen's list as a flavoring and named a spice as on hand that was marked as out.
**Description:** With one kit at most the phone's own model now starts in about 35 seconds where it took over 96, and it no longer repeats itself. What it suggests is the limit of a small model. More instructions were not tried: the same day's rule is that the app checks or does a thing before a model is told more.
**Fix:** A note at the top of the Kitchen window and of the Diet window, only while the model on the device is the chosen one. Kitchen: "You are using the model on this device. It is small, and its cooking suggestions can be wrong. For better answers, choose a larger model." Diet: "You are using the model on this device. It is small and is never asked for calories. A dish the built-in food table does not know, such as a restaurant meal, can be logged without numbers. With a cloud model chosen, those are estimated for you." The kits stay usable with that model (Matt chose the note over switching them off): lists, counts and the food table are the app's own work.
**Checked:** by the two windows' tests; the Kitchen's note seen at the OnePlus's screen size. The Diet window's note has not been seen drawn.

### KI-220 — After a recipe was given, nothing on the screen led to saving it or to telling the Kitchen it was cooked (two buttons added; seen on the OnePlus by Matt, 2026-12-19)
**Status:** Changed 2026-12-19. Reported by Matt that morning after Meal prep on the OnePlus: the recipe was printed and "there was no pop-up of meals you made, no way to name it or save it or anything".
**Description:** A recipe was saved only by the sentence "save that as a recipe". The Kitchen's questions about a cooked dish, what it used up, how many portions went in the freezer and how it went, were asked only after the dish was typed under Meals you made in the Kitchen window, or said. Nothing under the recipe said either.
**Fix:** Under a reply that reads like a recipe, while the Kitchen kit is on, two buttons. Save recipe keeps that reply word for word under Recipes and the line under it says the name it went under. I made it puts the dish under Meals you made and opens the Kitchen window with that section open, where the questions are asked at the top; for a recipe whose dish the app cannot name, the name is typed there. (The first build of that day said so in a toast instead, which was gone before Matt could read it.) Whether a reply is a recipe and what its dish is called is decided by the app (`recipes::reply_recipe`); nothing a model is told changes. The answer to the Meal prep button, which is dishes to choose from, gets no buttons. A recipe whose first line is a title and no heading is now named by that title instead of by the day, for the sentence too ("Big-batch ground beef chili — keto version, no beans:" is Ground beef chili).
**Not done, on purpose:** the ingredients of a recipe are not taken out of the kitchen when the dish is made (Matt: left for the work before 1.0; "I don't even know how we would handle things like spices").
**Checked:** by tests on both sides, and seen at the OnePlus's screen size: the two buttons stand in one row, and after I made it the Kitchen opens with "You made Beef chili. How many portions went in the freezer?".

### KI-219 — Resume, pressed in History at a found place, opened the conversation at its end (fixed, seen on the OnePlus by Matt, 2026-12-19)
**Status:** Fixed 2026-12-19. Reported by Matt that morning from the OnePlus: after a search he stepped to an older place where the word stood and pressed Resume, and the conversation "is not opening to the point where it says" the word.
**Description:** A conversation opened from a search result shows the newest message that holds the text, and a bar steps to the older ones. Resume then put the conversation into the main window at its last message, as it does for a conversation opened with nothing typed, so the place just found had to be looked for again.
**Fix:** In the page, app code only. Resume pressed while a found place is on screen hands that message to the main window, which opens the conversation there, puts the message in the middle and marks it for a few seconds, the way a memory's "Open conversation" does. With the marking cleared, or with nothing typed in the search box, Resume opens at the end as before.
**Checked:** by the History panel's tests. The main window's part has not been seen working on a device or in a practice copy.
**Not a fault:** the same morning the app closed as Resume was pressed. The phone's log holds one start that day, in the second a new build was installed, and Android's crash record for the day is empty.

### KI-218 — A text meant to be fixed went out of the Quick window as a question, and the model declined it (the switch made plain; not yet seen on a device)
**Status:** Changed 2026-12-18. Reported by Matt that evening from the OnePlus: he had the Quick window "set on correct text", and "it refused to do it because it found the text offensive".
**Description:** The Quick window has three choices in one row, Ask, Fix the text and Translate, with the Quick History button beside them in the same look. The chosen one is marked by a thin outline, and the choice is kept on each device by itself. On that phone the window had never been moved off Ask. So a text that was meant to be corrected went out as a plain question, twice: the model on the phone took it as something said to it and declined, calling it offensive, and a cloud model answered it. Neither was asked to correct anything. The app's own safety check passed the text both times; the refusal was the model's.
**How found:** the phone's log names each Quick request as a question, an edit or a translation, and both were questions. The page's saved settings on that phone hold no write of the Quick choice.
**Measured:** the same text as Fix the text with the same model (`chat_modes::tests::editing_trial`, the text handed in by `EDITING_EXTRA` and never printed): it came back corrected in three runs of three, not declined. Made-up texts in rough language likewise, three in the trial and two with stronger words kept out of the repository. The trial also shows the limits of that model as an editor: of six made-up texts it left "me and him was going" and "plummer" as they were, and "what time do the pharmacy close" in one run of three.
**Fix:** the three choices are one joined switch, and the chosen part is filled light blue with dark letters and a check mark (Matt: "have the chosen one filled light blue"). Quick History stays beside it. No wording changed and nothing a model is told. An update does not reset the choice; each device keeps its own.
**Checked:** by the window's tests and seen at the OnePlus's screen size with each of the three chosen: one row, nothing wraps.

### KI-217 — A dish that already had its answer to "How did it go?" was never asked what it used up, or how many portions went in the freezer (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by reading the code while Matt was about to test Meal prep; in the two test builds of that day, never in a release.
**Description:** The box at the top of the Kitchen window asked "How did it go?" of the newest dish while it had no answer, and the two newer questions were put into that same box: "Did that use up your ...?" and "How many portions went in the freezer?". A dish made again keeps its row and its answer. So a dish that had been rated Good, OK or Not again was never asked either question, however often it was made. "Did that use up your brisket?" was asked the first time a brisket was made and never after, which is the case the question was built for. Meal prep suggests the dishes that were liked first, and for every one of those the freezer question would not have come. The answers to the first question were also remembered by the dish alone, without the day it was made.
**Fix:** In the Kitchen window, app code only; nothing a model is told changes. The two questions belong to a making: they are asked of the newest dish when it was made today or yesterday, whether or not the dish was rated before, and what was answered is kept by the dish and the day. "How did it go?" is still asked once per dish. "None", to the freezer question, is now told to the app as well, so the batch is answered for on every device.
**After the update:** a dish made on 18 December that was answered for in that day's builds can be asked about once more.
**Checked:** by tests, and seen at the OnePlus's screen size with a dish already rated Good.

### KI-216 — After a dish's portions went into the freezer, the Kitchen asked whether making the dish had used them up (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Seen that day in Chrome at the OnePlus's screen size with made-up food, before any build held the meal prep question.
**Description:** After a dish is made the Kitchen asks, of each thing in the kitchen that the dish's name names, whether it was used up. Portions of the dish that went into the freezer stand there under the dish's own name. Six portions of beef chili went in, and the window asked "You made Beef chili. Did that use up your Beef chili?", with a button that would have taken them out again. The build of that afternoon could do the same after **Froze it** on a dish not yet answered for.
**Fix:** When portions of a dish go into the freezer, by the meal prep question, by Froze it or by "I froze the rest of the chili", the app notes with the dish that portions of that making are frozen, and the window does not ask about the freezer's entry that is the same dish. The note is kept with the dish in the database, so a second paired device does not ask either. The dish made again on a later day is a new making, of which nothing is frozen yet. A brisket in the freezer is still asked about after "Brisket" is made.
**Known gap:** the entry has to be the same dish by its words. "I froze the rest of the chili", said of a dish entered as "Beef chili", makes an entry called chili, and the window can ask about that one. "Put three chili in the freezer" is not read as freezing a dish, and is not noted.
**Checked:** by tests, the spoken path through the app's whole reply path, and seen in the same phone-sized view. The first build with the fix, of 18 December 17:40, kept the note on one device only; the note with the dish came later that evening.

### KI-215 — With the model on the device, what is missing for a recipe is named and not put on the Grocery list (open, a known limit)
**Status:** Open. Measured 2026-12-18 on the desktop with the device's model.
**Description:** A model on the device gets one kit at most (KI-204). For a dinner question or a dish picked for meal prep that is the Kitchen kit, and the Grocery kit's way of writing a change to the list is not in the prompt. Asked for the batch recipe of a chili with no kidney beans in the kitchen, the model said "Missing: kidney beans (you need to buy these)" in three runs of three and put nothing on the list. A cloud model, which gets both kits, put kidney beans on the list in three runs of three.
**For now:** the guides say so. "Add kidney beans to my grocery list" after the recipe does it.
**Possible fix:** the app reads the reply's sentence about what is missing and adds those things itself. Not built: a wrong reading would put odd things on the list.

### KI-214 — Plan my week planned every dinner of a week, and what was asked for was meal prep (changed, not yet seen on a device)
**Status:** Changed 2026-12-18 at Matt's word.
**Description:** Matt, after trying Plan my week: "It's a very cool feature, but I never really asked for that. What I had wanted was a way for you to look at what was in your kitchen and then do meal prep, where you cook a large amount of chili, freeze most of it." His ask of 3 December had been built as a dinner for each day of a week. Of the week he said: "Planning out your whole dinner might not really be practical because I'm not sure that everybody has everything in their kitchen at any given time to plan out a whole week's worth of meals." And of keeping both: "2 planning features is confusing, especially for a first launch."
**Change:** The Kitchen window has a **Meal prep** button at its foot, under "What can I make tonight?". It asks Zynkbot for two or three dishes worth cooking in a large batch from what is in the kitchen, each with what it uses, what would have to be bought and about how many portions it makes. Nothing goes on the Grocery list for a suggestion: the app drops any line a reply writes for one. The person says which dish, and its recipe for the batch comes back. The app keeps which dish was picked. When a dish added under Meals you made, today or yesterday, is called by one of that dish's words, the Kitchen asks, after "Did that use up your ...?", "How many portions went in the freezer?". The number goes into the freezer's list under the dish's name and the leftovers in the fridge stay; "None" is not asked again. A picked dish never cooked stops being asked about after ten days.
**What the model is told:** one note with the message that asks for meal prep and one with the short message after it, and nothing else. What the Kitchen kit says with every message is unchanged, and the counting is the app's.
**The week of dinners** is kept in the code and switched off: the window shows no This week and no Plan my week, the model is told of no plan and asked for none, and a plan line in a reply is not applied. Dinners already planned stay in the database and are not shown. It is in the roadmap for after 1.0.
**Measured** with the Kitchen bench, cases k23 to k25, three runs each on the device's model: the suggestions came with portions and no list change in every run, and the dish picked came back alone in every run, as a recipe with steps in two of three and as a list of ingredients in the third. A cloud model passed all three, and with the Grocery kit on it put the missing thing on the list (case d09 of the cloud set).
**Still to do:** three screens of the Kitchen tour describe This week and Plan my week. They are in Matt's wording and wait for his word.

### KI-213 — A History row showed the whole file path of the device's own model (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Seen in a practice copy of the desktop build while walking a test.
**Description:** A conversation's row in Conversation History names the model that answered. For the device's own model the app keeps the model file's path, and the row printed all of it: the folders, the file name and ".gguf". It ran off the right edge of the panel.
**Fix:** A path is shown as the file's name without ".gguf", the way the model menu names the same model. Other names are shown as they are.
**Checked:** by a test, and seen in Chrome at the OnePlus's screen size with made-up conversations.

### KI-212 — On a phone, sealing a copy seemed to do nothing: its two buttons were below the edge of the screen (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt on the OnePlus the same afternoon: "When I tried to export, it just flashed and didn't bring up a selection for send or save."
**Description:** The phone's log shows the copy was sealed each of the three times he tapped. The page drew the sentence and the two buttons of KI-208 under the block's last line, "Check a sealed copy". Opening the block (KI-206) stops with that last line at the bottom edge of the screen, so whatever was drawn under it was below the edge. On a computer the line that says where the file was written stood in the same place.
**Fix:** What a press brings stands directly under the button that was pressed. The sentence and the two buttons come under **Export a sealed copy**, above the explanation. What a check found comes under **Check a sealed copy**, in a line of its own, and no longer takes the place of the sealed file's sentence. The block is then brought into view, the whole of it where it fits on the screen.
**Checked:** by tests, and seen in Chrome at the OnePlus's screen size, with stand-ins for the app's side and the phone's side. With the code as it was, the Save button began 8 pixels below the edge after sealing. With the fix the two buttons and the Check link are on the screen, and so is what a check found. Android's own Save screen has still not been seen.

### KI-211 — The device's own model can repeat itself until it is stopped (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Seen that day in a practice copy of the desktop build, with made-up data.
**Description:** Asked "What can I make for dinner tonight?" with three kits in the prompt, the model on the device wrote two sentences and then the same two again, over and over, for 626 tokens until Stop was pressed. Nothing in the app ended such a reply: the words are picked with a temperature, top-k and top-p and no penalty for repeating, so it would have run to the 4,096-token limit, which on a phone is many minutes.
**Fix:** While the device's model writes an answer, the app looks at the end of the text every few tokens. When the same stretch stands there three times in a row, the reply is ended and one copy is kept: the text is cut after the first copy, at the end of a sentence where there is one. A stretch of up to 600 characters is caught. For a stretch shorter than 30 characters the repeating has to cover 240 characters, so "No. No. No." and a short list are left alone. Replies the app asks for in a fixed form, and background work, are not watched. How the model picks its words is unchanged, so ordinary answers are not affected. The log says when it happens: "The reply was repeating itself after N tokens; ended there".
**Limit:** an answer meant to hold the same line of 30 characters or more three times running, "write this sentence five times", is cut after the first.
**Checked:** by tests on made-up text. Not yet seen on a device.

### KI-210 — A suggested dinner can fall outside the week the Kitchen shows (set aside with the week of dinners)
**Status:** Not fixed. The week of dinners was set aside on 2026-12-18 (KI-214), so no screen shows a suggested dinner any more. The fault stays with the kept code and is named in the roadmap's entry for it. Seen 2026-12-18 in a practice copy; the week planned on a phone that morning ran the same way.
**Description:** "Plan my week" asks for the next seven days. Asked on a Friday, the answers so far ran from Saturday to the Friday after: a model names the weekdays, and a weekday that is today's is read as the one a week on. The Kitchen's **This week** shows seven days starting today, so the last suggestion is counted ("7 to choose from") and not shown, and **Keep all** keeps a dinner that is not on the screen.
**Plan, if the week comes back:** the list shows every later day that holds a dinner, so what is counted is what is shown.

### KI-209 — Save on an estimate in the Food log did not keep it (fixed)
**Status:** Fixed 2026-12-18. Found by Matt on the phone: "You can open it and select save, which is what I did, and it didn't turn then to say these are your numbers. It still says this is an estimate by Claude."
**Description:** A restaurant dish gets an estimate from a cloud model, and an estimate counts for that one entry. The way to keep it for the next time was three words inside the sentence under the entry's form, "Keep these numbers", drawn in a color and with nothing else to show they could be tapped. **Save**, the one button in the form, closed the entry and changed nothing when no number had been typed. He did not see the three words and pressed Save. The test instruction given to him described a button that the screen did not show as one.
**Fix:** Save on an estimate left as it stands keeps it: the numbers become the person's own for that food, as typed numbers do, and a move to another meal goes along in the same change. The three words are gone, and the sentence says "If the numbers look right, tap Save".
**Seen on the OnePlus, 2026-12-18:** Save kept the estimate and the orange line went. The same dish said again was logged with the kept numbers; the phone's log reads "as your numbers".

### KI-208 — On a phone a sealed copy could be sent, and not always saved (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt on the OnePlus: "what it opened only allowed me to send it somewhere."
**Description:** On a phone **Export a sealed copy** handed the file to Android's share sheet, and the app's note said "Choose where to send it or save it." The share sheet lists apps that take a file. On his phone none of them was a folder, so the file could be sent and not saved. He got it onto the phone by sending it to Zynkbot itself, which puts it in the share folder: the one place the design keeps a sealed copy out of, because linked devices can list it.
**Fix:** After sealing, a phone shows two buttons. **Save on this phone** opens Android's own Save screen, where the person picks the folder; the text is written there and the app keeps no copy. **Send it** opens the share sheet, as before. Both work on the same sealed file. The explanation under the button also says what a seal does not show: "It does not prove the date to anyone else. For that, send the file to someone the same day."
**Checked:** the page's side by tests; the Android side compiles. The Save screen itself has not been seen on a phone.

### KI-207 — With every conversation of the day pinned, nothing in History showed which were used today (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt: "we lost a today section ... I can't tell which threads were today."
**Description:** A pinned conversation is listed only under Pinned (his decision of 2026-11-18), and the conversation on screen only under Current thread. Both conversations he had used that day were pinned, so no Today group was drawn. A row gave the time of its last use and not the day.
**Fix:** A row gives the day with the time: "Today, 12:47 PM", "Yesterday, 9:15 PM", "Dec 4, 6:17 PM". Under Today and Yesterday, where the heading has the day, it keeps the time alone.

### KI-206 — The sealed copy line opened below the edge of the screen (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt: "the arrow doesn't show what drops down, and I almost missed it."
**Description:** "Advanced: a sealed copy of this conversation" is the last line of an opened conversation. Tapped, it opened its button and its explanation below the visible part of the page.
**Fix:** When the line opens, it is scrolled into view.

### KI-205 — Stop did not stop the phone's own model (fixed)
**Status:** Fixed 2026-12-18. Found in the OnePlus log of a test by Matt the same day: he asked the phone's model what to make for dinner, and no **Something else** button came under the answer.
**Description:** The question was sent, Stop was pressed three seconds later while the model was still loading, and the same question was sent again six seconds after that. Stop ended the page's waiting and nothing else. The phone's model never looked at the stop flag, which only the cloud streams read; and that flag is one for the whole app, cleared when the next turn begins. So the stopped question was read and answered in full, 183 seconds, with the second one waiting behind it. The second answer arrived five minutes after it was asked, when he had changed to a cloud model and gone on: it was saved at the end of the conversation, it took the first answer's place on the screen, and a line in it put something on the Grocery list. On the page the first answer's words had streamed into the second question's waiting message, which stayed "still writing", so the button did not come.
**Fix:** Turns are numbered as they begin, and Stop marks every turn begun so far (`stop.rs`; the page counts its sends the same way, `utils/sendTurns.js`). The phone's model looks for the mark before it reads, between the pieces of the prompt, and between the words it writes. Stopped before anything was written, the turn ends with nothing saved and the page shows no error. Stopped while writing, what is written stays, as with a cloud model. A stopped send that settles late no longer ends the waiting state of the send after it, and is not spoken. Also: the listener for a reply's words is now let go when a send fails. It used to stay, and wrote every later reply into that send's error message as well.
**Limits:** On a phone one piece of the prompt, 512 tokens, takes some twenty seconds to read, and the model is free again only when the piece in hand is done. The cloud streams still read the one flag: a Stop followed within a second by a new question could be missed there. Not seen.
**Checked:** unit tests for the numbering on both sides; the real model on the desktop was stopped before reading, stopped after 20 tokens, and answered the next turn in full. Not yet seen on a phone.

**Seen on the built app, 2026-12-18:** in a practice copy of the desktop build, Stop pressed while the question was being read ended the turn with no word written and no error, and the next question ran at once; Stop pressed while an answer was being written ended it there with what was written kept. One limit: a computer build that reads on the processor takes the whole prompt as one piece, so Stop pressed during the reading takes effect when the reading ends, about 20 seconds for 2,000 tokens. A phone reads in pieces of 512 tokens.

**Seen on the OnePlus, 2026-12-18:** Stop pressed while the question was being read ended the turn at once; the log reads "Stopped while reading the prompt (0 of 3268 new tokens read)". The question stayed on the screen, and sent again it got one answer in just under two minutes.

### KI-204 — With three kits on, a plain question to the phone's own model took 111 seconds (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18 in the code and measured on the desktop with the same model. Not yet timed on a phone. Measured that day on the OnePlus. Found by Matt: "It's probably been 30 seconds and it's at 23%."
**Description:** "What can I use in place of butter?" by voice, with Grocery, Kitchen and Diet on. The model had been unloaded after ten idle minutes: 7 seconds to load. The prompt was 2,254 tokens, read at 25 tokens a second: 89 seconds. The answer, 75 tokens: 16 seconds. About three quarters of the prompt was the three kits' instructions and lists (6,577 characters): Kitchen was sent for the words "what can I", Grocery because the message named something on a list, Diet by likeness to its examples. On the same phone from 7 to 11 December prompts were read at 21 to 52 tokens a second and took 4 to 38 seconds, so the size is what changed, not the phone. The answer also began by saying it had no list of substitutes in memory, then gave one.
**The same afternoon:** "What can I make for dinner tonight?" went with all four kits: To-do because the message named something on its list, Grocery by likeness, Kitchen and Diet for the word dinner. 9,159 characters of kit text, a prompt of 3,045 tokens: 134 seconds to read, 41 to write 213 tokens. The answer was two dinners in good order, and the first was built on a thing the prompt listed as out. A second answer to the same question (KI-205) wrote a line that put a recipe's name on the Grocery list.
**Fix:** A model on the device gets one kit at most. A cloud model gets every kit that fits, as before.
- When more than one kit fits a message, the app settles it itself where it can. A message that says something is out or has gone bad is the Grocery kit's. What the Kitchen window's own buttons ask is the Kitchen kit's: what to make tonight, "Something else" after it, meal prep and the choice after it. A plain task request never reaches this step: the app adds it before any model is asked.
- Otherwise the app asks the same model one short question, about 480 characters: which of these kits is this message for, or none. It is read apart from the conversation, in a small context of its own, so the conversation the model holds is not read again. The kit it names goes alone; "none" sends no kit.
- Grocery and Kitchen are one subject to a small model, the food in the house. Where both fit, a question that asks for no change is not offered the Grocery kit: with a model on the device a question changes nothing on that list in any case.
- When no usable answer comes (Stop, or an answer that names none of the choices), the kit whose own words the message says most.
- What the app checks after the reply goes by every kit that fitted, sent or not: a missed "we're out of", a task, the food log's nets.
- The log says what was decided: "[Kits] one kit at most for the model on this device: ...; left out: ...".

**Measured** on the desktop with Sophro, all four kits on, on the 184 messages of the routing check that need a kit: the kit needed is the one kept for 174. The model was asked for 147 messages and the app settled 18; the rest fitted one kit or none. Three were left with no kit where one was needed, and all 15 messages that are for no kit got none. Choosing by the kits' words alone, with no question, was right for 137 of 184: "add" and "put" are the Grocery kit's words and stand in most to-do requests. On the 41 reply cases with more than one kit on, 37 pass with one kit sent and 35 with every kit that fits. With the dinner question the kit text is about 2,650 characters where it was 9,178.
**Still wrong:** ten messages get the wrong kit or none. Among them: the Kitchen kit where the Grocery kit was needed ("add dish soap", "we need salmon for Friday", "can you jot down paper towels", "what am I supposed to grab at the market"), and no kit at all ("I already have eggs", "the passport is done", "I didn't have the toast after all"). "What am I out of?" with the Kitchen kit alone passes one run of three.
**Not yet seen on a phone:** how long the short question takes there (about 120 tokens, so some 4 seconds at the phone's speed) and the whole saving. Matt's dinner question took between 96 and 134 seconds to read that day; about 30 is expected.

### KI-203 — "Save that as a recipe" kept an earlier reply, under the day's date (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt on the phone the same day: the recipe was named "Recipe of December 18".
**Description:** He asked for a chili recipe by voice and got a few plain sentences, with no list of amounts. "Save that as a recipe" looks back through the last replies for one that reads like a recipe. The spoken chili did not read like one, and a reply from an hour before, about a logged restaurant meal, did. That reply was saved, and having no dish name it got the date.
**Fix:** The answer to a question that asked for a recipe counts as the recipe, however it reads, and the nearest one wins. Its name comes from the question: "Chili".

### KI-202 — "I took one pound of ground beef out of the freezer" did not lower the count (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt on the phone the same day.
**Description:** Six pounds of ground hamburger went into the freezer by voice. Two sentences then left the count at six. The first was misheard by dictation and went to the cloud model, which read "out of hamburger" and put hamburger on the Grocery list. The second said "ground beef": the app understood the sentence and looked for a freezer entry of exactly that name, where the list had "ground hamburger" and "85/15 ground beef". Finding none, it handed the sentence to the model, whose own line for the freezer the app does not accept.
**Fix:** A thing is found by its words: every word said is in the entry's name, or every word of the entry was said. One entry fits: its count goes down. None or several: the app says what the freezer holds and asks which. By the words, not by meaning: "hamburger" does not find "ground beef".

### KI-201 — A History search result did not show the word that found it (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt on the OnePlus the same morning: "it wasn't clear where the word was in them or how I would open it to where it said that."
**Description:** Each result carries one line of the text that matched. The line is one row wide, and the word stood about fifty letters into it, so on a phone it was cut off at the end of the row or fell outside it. Nothing said that a tap opens the conversation at the match.
**Fix:** The line now begins a few words ahead of the found word, which is bold. One line above the results says that a tap opens the conversation at the newest place the word appears and that the arrows at the bottom step to the others.

### KI-200 — Two things due in the same minute rang twice, and Stop silenced only one (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt the same morning on both phones: Stop did not stop the ring, and the app showed no Stop.
**Description:** An alarm and a repeating reminder were both set for 9:00. The Pixel's log shows the ring service started twice, half a second apart. Each start spoke its line and started its own tone. The service kept track of the newer tone only, so Stop (on the Stop page, on the notification, in the app, by "Hey Zynk") silenced that one and marked the ring as over. The older tone rang on with nothing left that could stop it, and the app, told the ring was over, showed no Stop button.
**Fix:** One ring at a time. Something that comes due while a ring is under way is shown in the notification and joins that ring; no second tone starts. An alarm or timer arriving during a reminder's ring no longer takes the reminder's place, so Stop still quiets the paired devices.

### KI-199 — Regenerate, and an edited message, sent the words without the pictures (fixed, not yet seen on a device)
**Status:** Fixed 2026-12-18. Found by Matt on the OnePlus the same morning.
**Description:** Two photos and a question went to one cloud model and the answer failed. He switched to another model and pressed Regenerate: the question arrived without the photos, and they were gone from the message on the page. Regenerate took the message's text, removed the message from the list and sent the text as a new message, which had no pictures of its own. Editing a message and saving it had the same gap. The log also held the failed request's start and nothing after it, so why the first model failed is not known.
**Fix:** A message sent again brings the pictures it was first sent with, for Regenerate and for an edited message. The reason a model's answer failed is now written to the log, in the provider's own words cut to 300 characters.

### KI-198 — Clear All says "on this device" and "restore from the backup later"; it does neither (fixed in the wording)
**Status:** Wording fixed 2026-12-17 (Matt: correct the two sentences now; a Restore that offers the cleared memories back is on the roadmap for after 1.0). Found the same day in a practice copy while trying Restore against the live Zynk Backup service.
**Description:** The Storage panel of the Memory Manager says "You can also clear everything on the device and restore from the backup later", and beside the Clear All button "Delete every memory on this device." Clear All records a deletion for every memory and sends those deletions to the paired devices on their next sync, so the memories go from every device, not this one. A Restore afterwards honors the deletions (KI-094, deletions win): in the practice copy, after Backup, Clear All and Restore, the result was "Restored 0 memories (0 already here, 27 deleted since the backup stayed deleted), 3 conversations (28 messages)". The conversations came back word for word; the memories did not. Someone who trusts the sentence loses every memory on every device with a backup that will not give them back.
**Fix:** The panel now says "memories already here are kept, and a memory you deleted after the backup was made stays deleted", and beside the button "Delete every memory, on this device and on your paired devices. A backup does not bring them back. It asks twice first." The first warning after pressing Clear All and screen 15 of the Memory tour say the same. The behavior is unchanged.

### KI-197 — "What can I make tonight?" suggests the same dinner each time (tester Mike, beta 2; received 2026-12-17; a "Something else" button built the same day, not yet seen on a device)

Mike's checklist for 0.9.7-beta2, item 18: it "worked on all 3 but suggested the same thing each time". Item 20, after he told it how a dish went: "the next suggestion was the same dish however with the adjustment for my reply - doesn't suggest a new dish?"

**Cause:** the model on the device answers the same question with the same words. It draws with a fixed seed (`local_models.rs`), and the kit asks for one or two dishes from what is in the kitchen, so the same kitchen gives the same dinner. Counted on the desktop with the phone's model in three made-up kitchens: the same dinner 26 times of 27 in fresh conversations, and 12 times of 12 when the question was repeated in one conversation. Other seeds gave other dinners but also dishes with food the kitchen did not hold, so the seed is left as it is.

**What was built (Matt: "make it a button that says something else", in the conversation and in the Kitchen window):** a "Something else" button under a dinner suggestion, and beside "What can I make tonight?" in the Kitchen window once a dinner was suggested. The words can be typed or said as well.

- A hidden sentence asking for a different dish was tried first. In ten made-up kitchens it changed the dinner on the first press every time, and on the second press the model wrote its previous suggestion again word for word in five of the ten (the ones with two or more kits on). Rewording the sentence, rewording the request, three other seeds and three ways of ordering the conversation did not change that.
- Matt then: "ask it to generate 3 recipes as possibilities, and if the same one pops up, block that one and select another". So with a model on the device the app asks for three other dinners in one answer, does not show the answer while it is written, and reads the lines itself (`dinner_ideas.rs`). It drops a dinner that names a food the kitchen does not hold, a dinner already suggested in the conversation, and a double; it shows the first that is left and keeps the others. The next press is answered from the kept ones with no model call. When none is kept the model is asked again, and when nothing new comes back the app says it has no other ideas.
- A cloud model is told in one sentence to suggest a different dish and answers in its own words.

**Counted with the list (ten made-up kitchens, two runs each):** a dinner that was new and could be made from the kitchen was shown 20 times of 20, with 24 more kept. Before the kitchen check, two of the ten first dinners could not be made (shrimp and broccoli in a kitchen with neither). Asked again after the kept ones were used up, seven kitchens of ten gave further new dinners and three said there were no more.

**Limits:** two dinners are told apart by the words of their names, so the same dinner under quite different words can still be shown twice; a food the app does not know by name is not checked against the kitchen. Not measured with a cloud model.

**Not yet seen:** on a phone, in the Kitchen window, or by voice. Coming back to a dish with the person's note applied (item 20) is what the kit was built to do and stays.

### KI-186 — The first real payment for Zynk Backup: the page after paying was missing, and the app still asked for payment (Matt, 2026-12-11; both fixed the same day)

The first run of Zynk Backup against the deployed service and the payment company's test side: sign in by emailed code, pay, back up. All three worked, and the backup was stored whole. Two faults showed.

- **Fixed: the page shown after paying did not exist.** The payment page returns the person to `containai.ai/zynkbot/backup/thanks/`, and the website had no such page, nor the Zynk Backup page the cancel link and the card page return to. The person paid and saw "404". Both pages were published the same evening, at Matt's word, with their draft wording for him to review. Until the service opens nothing on the site links to them and search engines are told to skip them.
- **Fixed: the line "The payment page is open in your browser…" stayed on an account that was already paid.** It was cleared only by pressing "Check again", and the panel learned of the payment another way (a backup was pressed). Now the panel looks again by itself when the person comes back to the window, and every five seconds for five minutes while that line shows; the line goes when the payment is seen. Test: `ZynkBackupPanel.test.jsx`, the return from paying.

Not a fault, but it read as one: the app said "Backed up 27 memories" on a copy holding 43 rows. The other 16 are Zynkbot's own notes about itself, which every copy carries and a backup leaves out on purpose.

### KI-185 — What one of a person's own devices could do to the others, and two faults in file sharing (a second reading of the code, 2026-12-11; fixed the same day)

On 11 December the pairing, sync and file-sharing code was read a second time by a different model (OpenAI's gpt-5.5, the public source only), and each of its findings was then checked against the code. Three of its guesses were wrong: no stranger on the network and no device linked for file sharing gets into a sync route. What held up is below. In all but the last three, the one who misbehaves is a device already paired for sync, that is, one of the person's own devices that has been taken over. Such a device can already read and write everything that syncs, so none of this opened the person's data to anyone new; it is what that device could do beyond that.

**What was wrong, and the fix.**
- **An introduction named its introducer in the request.** A device that joins a sync network is introduced to the others. The handler trusted the introducer's id from the request body, and wrote the new device's certificate over a row it already held unless that row was a synced one. One paired device could add a device in another's name, with no code, and could put a certificate of its choosing on a friend's device linked for file sharing, making it a synced one. Now the introducer is the device whose certificate the connection showed, an introduction carries a certificate, and a device known by another certificate keeps it (`zynklink::certificate_fits`, the rule linking has had since KI-181). The same rule holds for the list of devices a pairing brings with it, on both sides.
- **"I removed you" could name anyone.** The removal notice was not tied to its sender, and a removal passed along could name any row: a friend's linked device, whose certificate was then cleared, or the receiving device itself. Now the notice is the sender's own, and a removal passed along is carried out only for another synced device.
- **A request could say it was from another device.** The sync handlers read the sender's id from the `x-device-id` header, and nothing compared it with the certificate. A pull in another device's name moved that device's place in the queue, so it could miss changes. One check in `transport::require_verified_device` now refuses a request whose header names a device other than its sender. The presence signals (heartbeat, goodbye) and chat delivery between one's own devices are tied to the sender the same way.
- **A pairing could be written down without a certificate,** which left a device nothing could ever recognize. A pairing with no certificate, or in this device's own name, is refused.
- **A pairing code was made at every start,** live for ten minutes though nobody had asked for one, and it was printed to the device's own log. No code is made now until the ZynkSync page is opened.
- **Removing a device from sync broke a file-sharing link with it (a fault, no attacker needed).** The removal cleared the certificate the link is recognized by, on both devices, and the link then asked to be made again. The certificate stays; sync is shut by the synced mark alone.
- **A paused link still served files.** Pausing stopped this device from sending and did not stop it from answering. A paused device is now refused the folder list, the file list and downloads.
- **A linked device was sent the full path of each shared folder,** and the file list did not ask whether the folder was this device's and shared for reading. It is now sent the folder's name only; the list and the download ask both questions. Nothing could reach another row through this today; it is closed all the same.

**Left as it is, by decision.** `/api/zynksync/info` answers anyone on the network with the device's name and id: the address check between paired devices needs an answer from a device that is not the one expected. A device paired for sync is trusted with everything that syncs; that is what pairing means.

**Tests.** `sync_harness_tests.rs`, r1 to r6: each sets up two or three synced devices and a friend's linked one, sends the request a taken-over device would send, and checks what the receiving device holds afterwards.

**Open.** Not yet run between real devices: test 192 (pairing and linking on this build) covers the ordinary paths.

### KI-189 — In Z chat, a selection that ran past the edge of the list took every message, and one message could not be copied alone (Matt, 2026-12-16; fixed and seen working the same day; Matt: "The ZChat fix is working")

**Seen.** Matt, texting between his devices: "We are running into the same problem again ... if you scroll off of the page, the entire page gets highlighted and everything gets copied. Also, each message should also have the copy symbols, etc., if you just want to copy a message."

**Cause.** The fault of KI-184, in a list that never got its fix: the guard was attached to the conversation and to nothing else. Z chat added a cause of its own. Every three seconds the window fetched the messages again, replaced the list with the same messages and scrolled to the end, also under a finger that was selecting text.

**Fix.** `ZChatModal.jsx`. The selection guard (`attachSelectionPin`) is on the message list. The list is replaced only when a message differs (`sameMessages`), so when nothing arrived nothing is redrawn and nothing scrolls. The window does not scroll to the end while text in the list is selected. Every message has a Copy symbol beside its time, which shows a check mark for two seconds. Five tests in `ZChatModal.test.jsx`; the one about the three-second fetch fails with the fix taken out.

### KI-184 — Selecting text across more than one screen of the conversation took the whole conversation (Matt, 2026-12-11; fixed the same day, and seen fixed on the Pixel)

**Seen.** Matt, on the phone, selecting part of a long reply to copy it: "when the highlight that's at the top scrolls off the window frame, it suddenly highlights the entire conversation." Going the other way, when the end of the selection left the bottom of the window, everything below the chosen text was copied as well. "It's a serious problem. I copy and paste out of the window all the time."

**Cause, as far as it can be read without a phone in hand.** The conversation is a scrolling box inside the page, not the page itself. On a touch screen the browser keeps the far end of a selection as a point on the screen. Once that end has scrolled out of the box, the point lies on whatever is drawn there instead, and the next move of the near handle selects from that: the top of the conversation, or its end. Nothing in the page removes or redraws messages during a scroll; that was checked first.

**Fix.** `src/utils/selectionPin.js`, attached with the conversation's scroll listeners. It remembers the last selection it accepted. An end that is out of sight has no handle, so the person cannot have moved it; when such an end jumps outward, it is put back and the other end keeps where the finger put it. It acts only on a touch screen (a mouse drag does not have the fault) and only for a selection in the conversation. Four tests in `selectionPin.test.js`.

**Seen fixed.** Matt, on the Pixel with build e38e964, the same day: "The selection fix worked perfectly." One thing it costs: "Select all" from the phone's menu, used while part of a long selection is already out of sight, is held back to that selection.

### KI-183 — The search card's button sat below the screen (Matt, 2026-12-11; fixed the same day, not yet seen on a device)

**Seen.** Matt, on the phone: "the card that comes up where you hit web search to do the search always appears off the bottom of the screen, and you have to scroll down to get to it."

**Cause.** The reply that asks for a search and the card under it were drawn in two passes. The message arrived, the conversation scrolled to its end, and only then did the message switch its card on (`ChatMessage.jsx` kept "show the card" in a state set by an effect one pass later). The card, with its query box and its button, was added below the place the conversation had just scrolled to, and nothing scrolled again.

**Fix.** The card is drawn in the same pass as the message, and when the newest message carries a search card the conversation is brought to its end again, as it is for the check-in card. With it, at Matt's word, a checkbox on the card and in the list of sources under an answer: "Show me the search before it runs". It starts checked. Unchecked, a typed turn searches at once, as a "Hey Zynk" turn always has. The choice is kept on the device.

**Open.** Not yet seen on a phone.

### KI-182 — Told a new fact that differs from a stored one, the on-device model said "I don't have that" (the price of KI-180; fixed 2026-12-10)

KI-180's sentence ("The user is {name}. Call them "you".") was taken with a measured price: `cases.json` s03 and s09, an address stated while another is stored, got "I don't have that address. You live at ...?" Matt asked whether the instructions are too much for the on-device model and whether its features should be limited. The answer measured here: keep the features and take a judgment away from the model.

**What was tried first, and did not hold.** A line placed just before the message when the code could tell it was a statement ("The user is telling you this, not asking ..."), in five wordings, two passes each. The best fixed the typed address (s03) and not the dictated one (s09, lower case, no punctuation), and replies that passed the checks still read "I don't know where you live. You said you live at ...". On a statement with no memories at all the line also made the model remove milk from the grocery list on "I had milk with breakfast" (0 to 2 right of 3, from 3 of 3), so a line there is not free.

**Fix.** `tells_not_asks` in `conversation_engine.rs` decides in code whether a message plainly tells something about the person and asks nothing: it opens as such a statement does ("I ...", "My ...", "We ...", "Just so you know ...", "Remember that ...") and holds no question mark, no request opening ("I need", "I wonder", "I can't find", "I lost" ...) and no question word inside. It is deliberately narrow; when it does not fire the prompt is exactly as before. When it fires and memories were recalled, the on-device prompt is built without them. Nothing is added to the instructions. Saving is untouched (its own call).

**Measured** (Sophro 4B, three runs a case; the clock in the prompt makes two passes of the same text differ by a few runs, so each row is two passes unless marked):

| Set | before | after |
|---|---|---|
| `cases.json` (93 runs) | 80, 79, 81, 84 | 90, 90 |
| grocery (159) | 136, 141, 139, 139 | 144, 141 |
| kitchen (66) | 58 (one pass) | 63, 62 |
| diet (138) | 118 (one pass) | 118 (one pass) |
| to-do (177), recipes (48), hands-free (243), voice (15) | all right | all right |

s03, s09 and s10 are right 3 of 3 in every pass after. Replies read: "You live at ... That's your address, right? Let me know if you need anything about that place."

**What it costs.** The on-device model's reply to a plain statement does not draw on older memories ("I switched Pepper to a grain-free food" is answered from the conversation, not from the memory of the dog). In the replies read, one of sixteen to such statements carried an invented detail (a date the dog was got); replies with the memories present invent small things at a similar rate. A statement the detector misses is handled as before, with the old fault possible. Not run on a phone: same prompt code and model file as measured here.

### KI-181 — ZynkLink let a file request in on a user id named in the request, and sent its code (roadmap item "ZynkLink mTLS cert exchange"; fixed 2026-12-10)

Known since the transport was split out in September and listed on the roadmap as a gap that had to close before v1.0. It applies to file sharing and chat between **linked** devices (ZynkLink), not to ZynkSync between one's own devices, which has pinned certificates since September.

**What was wrong.**
- Linking exchanged no certificates. The joining device sent the six-digit code in a request to whoever answered at the address typed (the same fault as KI-179).
- Every later request (`directories`, `files`, `download`) was let in by `check_zynklink_authorized`: a user id in the request's body that had an active link. A user id is not a secret; anyone on the network who had seen one could list and download what was shared.
- `deliver-chat` and `notify-unpaired` checked nothing: anyone could put a chat message into a thread in any device's name, or end a link by naming a device.
- Every client that called a linked device accepted any certificate, so it would send its requests to whatever answered at the stored address.
- Found while fixing: the unlink notice sent a user id where the receiver read a device id, and for a link-only device went over the sync client, which does not know that device's certificate. A link-only device never learned it had been unlinked.

**Fix.**
- Linking runs the exchange of `pair_exchange.rs` (purpose `FileSharing`) on the code, in two requests, `link/begin` and `link/finish`. The code is never sent; a request that does not open is a wrong guess, and five cancel the code. Inside the sealed messages each device tells the other its certificate, and each stores it in `zynk_devices.tls_cert_der`.
- One code waits at a time: a new code ends an unused older one. The device row and the taking of the code are one transaction, so one code links one device and a loser leaves no trace.
- A device already known by another certificate is refused (`certificate_fits`). Without this, someone handed a link code could name one of the owner's own synced devices and put their certificate in its place.
- Every other ZynkLink route sits behind `require_linked_device`: the connection's certificate must be that of a device with an active link to this one. The handlers no longer read who is asking from the body. A chat message is taken only if it is from the linked device and for this one; an unlink notice unlinks the device it came from and no other.
- A linked device gets a `LinkedDevice`, not a `VerifiedDevice`: the sync routes stay shut to it. `sync_paired` is not touched by a link.
- Calls to a linked device go over `client_for`: one client for one device, accepting that device's certificate and no other, showing this device's own. The shared sync client was left alone on purpose; adding other people's certificates to it would let a linked device answer in place of a synced one at a stale address.
- The two routes that took the code now answer only "update Zynkbot". A joiner meeting an older version says the same in its own words.

**Tests** (`sync_harness_tests.rs`, two or three devices on one machine): l1 linking exchanges certificates, gives file sharing both ways and no sync; l2 a stranger, with or without a certificate of their own, gets 401 on all five routes whatever they name, and one linked device cannot unlink another; l3 wrong codes write nothing, five cancel the code, one code links one device, a new code ends the one before; l4 a link cannot replace a known device's certificate, and a synced device can link and stays synced; l5 a linked device speaks only in its own name; l6 the client for a linked device refuses another device at that address, and a link without a certificate says to link again.

**What it costs.** A link between two people made by an older version holds no certificate and stops working: both unlink and link again, once, both on the new version. Links between one's own synced devices carry over, since those certificates are already held. Old and new versions cannot link with each other.

**What is not claimed.** As KI-179: the `spake2` crate is unaudited. Not yet run on real devices, and not yet compiled for Android or Windows. A linked device may ask for any shared folder by its number: every folder shared is shared with every linked device, as before. The ZynkLink page marks such a link with "Link again".

### KI-180 — The on-device model answered about the user as "I" or in the third person (Einstein demo check, 2026-12-10; fixed, with a measured price)

Matt asked for the Einstein demo to be tried as a newcomer would, before a security reviewer does. The demo's data was current (rewritten 2026-11-03: 67 memories, 68 links, loads in seconds, right in the Memory Manager and on the Map), and recall found the right memories for each question. The replies of the on-device model (Sophro 4B) were the fault: "Where was I born, and who were my parents?" got "I was born in Ulm, Germany. My parents were Hermann Einstein and Pauline Koch."; "I call myself a pacifist. Did I ever do anything that goes against that?" got "I don't know who you are, so I can't say. If you're referring to Albert, ..."; and the thread's own title came out as "Misattributed Identity and Citizenship Claims".

**Cause.** Not the demo's old dates and not only its famous name. Measured with `labs/reply_bench` on made-up sets for Albert and for an ordinary "Sam", each with 1879-era and recent dates, three runs a case: Albert's birth question was answered as "I" 6 times of 6 whatever the dates; Sam's citizenship question as "Sam holds dual citizenship" 6 times of 6. The on-device prompt said "The user's name is {name}. Use it occasionally, never as the first word." and listed the memories as "{name} was born ..."; nothing said the {name} of the memories is the person being answered.

**Wordings measured** (24 runs for each person; the standard set `cases.json` is 93 runs, 87 right before):

| Name sentence | Albert | Sam | cases.json |
|---|---|---|---|
| as it was | 15 | 15 | 87 |
| "The user is {name}. Call them "you". Use the name occasionally, never as the first word." | 24 | 24 | 84 |
| "The user's name is {name}. Speak to {name} as "you". ..." | 22 | 22 | 83 |
| "The user's name is {name}; in your reply {name} is "you". ..." | 16 | 24 | 83 |
| "You are talking with {name}. The memories are about {name}, so in your reply {name} is "you". ..." | 9 | 24 | not run |
| the name in the memories' heading instead | 19 and 11 | 17 and 16 | worse on the cases with memories |

(Two of my own checks misfired, on "Hans Albert became" and on "who you are" in a right answer; the counts above leave those out.)

**Fix.** The second row, in `conversation_engine.rs`. The five recent-date cases for Sam are kept as `labs/reply_bench/cases_voice.json`, so a later change to the on-device prompt is scored on voice too.

**The price.** Every wording that says "you" brought back, in one case, the fault KI-106 removed: told a new fact that differs from a stored one (`cases.json` s03 and s09, "I live at ..." with another address stored), the model answers "I don't have that address. You live at ...?" 3 runs of 3, where it was right 3 of 3 (s03) and 1 of 3 (s09). The fact is still saved: saving is a separate call. On `cases_grocery.json` the count went from 143 to 141 of 159, two cases lost and three gained. Matt chose the sentence with these numbers in front of him (2026-12-10). A wording with no price was not found in six tries. The price itself was removed the same day another way: KI-182.

**Also.** The demo now refuses to load beside memories of one's own (it replaced the profile's name with "Albert"); the help text said 59 memories and says 67. Not measured: a cloud model on the demo, and the phone itself (same prompt and model file as the desktop measurement).

### KI-179 — ZynkSync pairing sent the code itself (security review, 2026-12-10; fixed)

The main finding of the review (its S1), kept out of this file until fixed. `ZynkSyncService::add_device` posted the six-digit code to the showing device's `/api/zynksync/verify-pairing` with a client that accepts any certificate (it must: the two devices have not yet exchanged theirs), and the two certificates then crossed in the same request and its answer. So the code was the only proof of who was who, and it was handed to whoever answered. A party able to stand between the two devices on the network (the same Wi-Fi, a hostile router) could answer the joining device, take the code, use it itself against the showing device within the code's ten minutes, and give each side its own certificate. Both devices would then hold the interloper's certificate as the other's, and sync, memories and keys included, would pass through it. Everything after pairing was found sound: each request is checked against the exact certificate held for that device. The fault was only in how the first certificates were exchanged.

**Fix.** `pair_exchange.rs`: SPAKE2 (RFC 9382) through the `spake2` crate from RustCrypto, the code as its password. Two requests replace the one: `/api/zynksync/pair/begin` exchanges the two SPAKE2 messages; `/api/zynksync/pair/finish` carries what the joining device says of itself, its certificate included, sealed with AES-256-GCM under a key derived from the exchange, and the answer, with the showing device's certificate, comes back sealed the same way under a second key for that direction. A sealed request that does not open is a wrong guess (five cancel the code, KI-175); a run begun and never ended tells its caller nothing and is not counted; the code is ended in one SQL statement, so of two requests sealed with the same code one goes on. The old route answers "update the other device" and reads nothing. The `/api/identity/verify-sync-code` and `/api/identity/consume-sync-code` routes, their three Tauri commands and `sync_codes.rs` are removed: unused by any page, and they took a code in the request.

**What it costs.** A device on this version and one on an older version cannot pair with each other; each says which to update. Paired devices are untouched.

**What is not claimed.** The `spake2` crate has had no independent audit (its README says so); it is the implementation Magic Wormhole uses. None of the mathematics is this project's own. Six digits give a party who takes part in a run one guess in a million, five times per code. ZynkLink between two people was a separate item, closed the same day as KI-181.

**Tests.** `pair_exchange::tests` (nine: the right code, a wrong one, a party in between with a guessed code, a passer-on, a changed byte, a message played back, the two purposes, the same side twice, spaces); `sync_harness_tests` p1 to p4 and the rewritten s2, s4 and s6, over real HTTPS between two services; every other two-device test pairs through the new exchange.

### KI-178 — Database review: four findings left for after beta 3 (2026-12-10; open)

None loses data in ordinary use; each is a weakness that has been in every release.

(1) **The database settings apply to few of its users.** `db.rs::create_pool` sets write-ahead logging, `synchronous = NORMAL` and a 15-second wait for a lock. About 130 other places open the database with `SqlitePool::connect(url)` and get sqlx's defaults: a 5-second wait and a full disk sync on every write. On a phone each small write is slower than it need be, and a writer that waits more than 5 seconds behind a sync batch gets "database is locked"; many call sites drop that error. The lock wait is read from the code, not measured. Fix: one `db::open()` used everywhere.

(2) **Times are written in two forms.** Rows made on the device take SQLite's `datetime('now')` ("2026-12-10 18:48:56"); rows from sync or a restore are RFC 3339. Two comparisons are wrong for it: `commands/checkin.rs` compares `m.created_at` unwrapped, so a check-in question can be skipped wrongly across midnight, and ZChat orders by `sent_at`, where sent messages take the default and received ones are RFC 3339, so within one UTC day a person's own messages sort before the other side's. Fix: wrap or bind the two, write one form from now on, and normalize the old rows in a migration (inside `sync_suppress`, and without rebuilding `memories`).

(3) **A failed migration is only logged.** Migrations run on a background thread at start while other tasks are already reading, and a failure prints one line: the app would run on the old structure and writes would fail quietly. A tester who goes back to an older build meets "previously applied but missing". Fix: migrate before anything else starts and show the error.

(4) **One index is missing.** `WHERE content = ?` on `memories` is a full scan, once for each incoming memory unknown by id in a first sync and once for each memory in a restore. Slow with many memories, not wrong.

Also noted, for after v1.0: two tables and about a dozen columns that no code uses.

### KI-177 — A restore lost the kits; same-worded entries merged; a typed title could be replaced; deleted text stayed; deletions could return (database review, 2026-12-10; fixed)

Found by a read-only review of the schema and of the code that moves rows between devices. The memory system itself (ordinary memories, links, threads) was sound; the faults sit where newer features met code written before them.

(1) **Backup and restore stopped at the columns of October.** `commands/backup.rs` saved 14 memory columns. `tags`, `expires_at`, `event_date`, `temporal_status`, the check-in columns, `provenance_json`, `sync_id` and `updated_at` were not among them, nor a thread's `pinned_at`, `closed_at` and `title_by_user`, nor a message's `input_mode`, `sources_json` and `sync_id`. The kits find their rows by tag (`tags LIKE '%"kit:…"%'`) and the Memory Manager hides the kits' namespaces, so a restored kit row showed nowhere. Fixed: `memories_for_backup` and the restore carry every column, `BUNDLE_VERSION` is 3, and a restored row keeps its `sync_id`, so the other devices know it as the same row. A kit row in a version 2 bundle has no tags to restore; it is left out and counted (`kit_rows_without_details`), and the result says so. Tests: `a_restore_brings_back_what_the_kits_hold`, `a_kit_row_from_an_older_backup_is_left_out_and_counted`.

(2) **Two rows with the same text were one row to sync.** `sync_outbox::apply_memory` matched an incoming memory of unknown `sync_id` by `content` and gave the local row the incoming name; `apply_delete` then deleted every copy with the same text hash, and the hash stayed as a tombstone that refused the text afterwards. Right for ordinary memories, which are the same memory when they read the same. Wrong for a kit's rows: the food log writes identical text for a repeated entry, and a grocery item and a task of one name read the same. Fixed: a row with `source_type = 'kit'` is matched by `sync_id` only, in `apply_memory`, in the delete sweep and in restore. Its deletion travels without text (migration 0032 rewrites `trg_memories_outbox_ad`) and is recorded under `sync:<sync_id>` in `deleted_memory_hashes` by a trigger, so it is written whoever deletes the row and whether or not sync is running. An older peer handles such a deletion correctly: it names the row and carries no hash. Test: `d1_two_entries_with_the_same_words_stay_two_and_deleting_one_leaves_the_other`.

(3) **`title_by_user` (0030) did not travel.** `load_sessions` and `apply_session` did not carry it, and the title merge took the peer's title whenever its `last_active` was not older. Fixed: 0032 adds `title_at`; both fields travel; `apply_session` never lets an automatic title replace a typed one, lets a typed one replace an automatic one, and between two of a kind takes the later `title_at`. An undated title from an older peer follows the old rule. Test: `d2_…`.

(4) **The outbox kept deleted text.** `trg_conv_messages_outbox_ad` stored `OLD.content`, which no code read; the memory trigger stored the content so that its hash could be sent. `prune_outbox` ran only inside an exchange with a peer, so a device with no peer kept every row. Fixed: 0032 recreates the message trigger with no payload and clears the stored ones; `seal_deleted_text` replaces a deleted memory's text by `sha256:<hash>` after each deletion, at start and before each prune; `tidy_queue` runs at start and when a device is removed, and empties the queue when no device is paired (a device that joins later is sent the live tables and the deletion records). Test: `d4_…`.

(5) **Deletion records were not dependable.** `clear_sync_data_db_only` deleted all of `deleted_memory_hashes` when the last peer left; `clear_conversation_history` wrote no `deleted_sessions` rows; a local deletion used `INSERT OR IGNORE`, so a second deletion of text added again kept the first deletion's time; and with no sync service running no record was written. Fixed in all four places (`record_memory_tombstones`, `conversation_history::clear_all`). Test: `d3_a_deletion_holds_when_a_device_is_removed_and_paired_again`.

### KI-176 — Three ways something could leave the device, or be read on it, without the person's word (security review, 2026-12-10; fixed)

Found in the review's reading of where keys are kept and of what leaves the device.

(1) **Android's own backup.** `AndroidManifest.xml` did not set `android:allowBackup`, and Android's default is true. The app's data sits in `files/zynkbot` (the database, the `.env` with the keys, the backup key, the seal key), all of it inside what Auto Backup and device-to-device transfer take. Whether a copy was ever taken is not known: Google refuses an app's cloud copy above 25 MB, which the speech model alone probably exceeds, but that is an accident of size, and the transfer to a new phone has no such limit. A carried-over folder would also give two phones one sync identity. Fixed: `allowBackup="false"`, `data_extraction_rules.xml` (Android 12 and later) and `backup_rules.xml` (earlier) leave out every domain for cloud backup and for transfer. `BackupOptOutTest` reads the three files from the source tree, so a regenerated manifest that drops the lines fails.

(2) **A chosen on-device model that cannot load.** `commands/chat.rs::generate_reply` treated a local backend that could not load like a provider with no key and went on to `get_best_available_backend`, which ends at the first cloud provider with a key; `android_jni::resolve_voice_backend` did the same for hands-free, and `App.jsx::fetchModels` cleared a model path that was no longer listed and chose the next model in the default order. That order was built for a new phone with a key and no choice made (tester, 2026-09-22), where it is right. For a person who chose the model on the device it sent the message and its recalled memories to a cloud provider with no notice beyond "Waiting for Claude…". Fixed: a backend string that is a model file (`chose_a_model_on_this_device`) is replaced only by another model on the device (`stand_in_on_this_device`); with none, `CHOSEN_MODEL_GONE` is returned and nothing is sent. Hands-free hands the path on unchanged so the same rule answers. At start the page keeps the choice and shows a notice once (`utils/modelChoice.js`). The placeholder `local` and a missing provider key fall through as before.

(3) **File modes on Linux.** `.env`, `.env.bak`, `backup.key` and the data folder were written with the account's default mode (664 and 775 on the desktop checked), so another account on the same computer could read the keys and the database unless the home folder itself was closed. `seal.key` was already 600. Fixed: `env_file::write_private` creates these files as 600, and `close_data_folder` at start sets the folder to 700 and closes files written by earlier versions.

### KI-175 — Codes for pairing and file sharing could be guessed more often and for longer than meant (security review, 2026-12-10; fixed)

Found by reading the routes a device that was never paired can reach. None of these let such a device read or add a memory: every sync request is checked against a paired device's exact certificate. (1) `verify_pairing_inner` counted wrong guesses per caller's address, so the five-guess limit did not hold against many addresses; and an address that had spent five was turned away for good, new code or not. (2) `verify-code` and `accept-code` for file sharing, and `verify-sync-code`, counted nothing. (3) `pairing_code_expires_at > datetime('now')` compared an RFC 3339 time ("…T16:05…") with SQLite's ("… 16:10…") as text, so a code lived until the date changed in UTC, and the handler never cleared a code after it had paired a device; the same comparison was used for sync codes and file-sharing codes. (4) `consume-sync-code` did not check its code, and `accept-code` wrote the caller's device row before checking: any device on the network could be listed, or move a real device's stored address. (5) Codes were printed in the log, which a problem report carries. Fixed: `Transport::wrong_guess` counts per kind of code for the whole device and the fifth cancels the live codes; `datetime(expires_at)` on both sides; a pairing code is cleared on its first use; both routes check the code first; the log lines name no code. Tests `s2`, `s3`, `s4`, `s6` in `sync_harness_tests.rs`.

### KI-174 — Grok's plain call was never told to think little (found in measurement, 2026-12-10; fixed)

Measuring Grok 4.7 as the new default, it scored the same as Grok 4.5 and took twice as long: 12.2 seconds a reply against 6.5 on the same 14 to-do cases run at the same moment. `llm/xai.rs::send_message`, the call that is not streamed (the memory decision, and replies outside the streamed chat path), sent no `reasoning_effort`, while the streamed call in `llm/openai.rs` has sent "low" to every Grok from 4.5 up. With the field sent: 4.8 seconds for Grok 4.7 and 4.0 for Grok 4.5, 14 of 14 both; then 163 of 165 for Grok 4.7 over the four sets, the two "misses" being right answers in other words (see BENCHMARKS 5h). A Grok that does not think (grok-3) is sent nothing, as before.

### KI-173 — Mistral's large model lost the first words of every answer, and thought its allowance away on memory calls (found in measurement, 2026-12-10; fixed the same day)
**Status:** Fixed (found while measuring KI-172, not reported by anyone; not yet seen on a device)  
**Affected:** Mistral with the model "mistral-large-latest", in every reply and every memory call, since Mistral began to stream that model's thinking. Since when is not known. Mistral Small was not affected.

Two faults, both from the same change at Mistral: its large model now thinks before it answers.

**The first words were lost.** The model streams its thinking as a list of parts where every other provider and model sends a plain string, and the first words of the answer arrive in the same piece as the last of the thinking. The app skipped any piece that was not a plain string, so the answer began a few words in. In a conversation that is a reply starting mid-sentence. In a memory call it is JSON without its opening, from which no fact is read: on the nine picture cases of KI-172 the model wrote the right facts and the app read 7 of 26 details. Fixed: the words of the answer are taken out of such a piece and the thinking is left out (`llm/openai.rs`, `text_of_delta`, with a test on the three shapes seen). The model then kept 25, 18 and 25 of 26 details in three runs.

**It thought its allowance away.** In 4 of those 27 calls the model spent its whole allowance of 4,096 tokens thinking and wrote no answer, which the app reports as an error and the memory job tries again. Mistral's reasoning guide says this model thinks at "high" when the request says nothing, cannot switch thinking off, and takes low, medium or high. The app sent nothing. Fixed: "low" is sent to Mistral Large, as it is to GPT and Grok (`reasoning_effort_for`; Mistral's other models are sent nothing, as before). Two runs on eleven cases after that: 27 of 27 details each, nothing kept unasked, no call without an answer, 144 and 160 seconds where a run took over 300. The test through the whole chat path (KI-172, c18) passes on it.

### KI-162 — A restaurant dish that shares its name with a packaged product is counted by the food table's guess, not by an estimate (found in the desktop test copy, 2026-12-09; fixed the same day on Matt's go, not yet seen on a device)

With a cloud model chosen, "I had the grilled salmon rice bowl at" a made-up cafe "for lunch" was logged as the table's "Fish, salmon, Atlantic, farmed, cooked, dry heat": 233 kcal and 0 g net carbs, for a bowl of rice. The reply said "One product online matches for "grilled salmon rice bowl": tap it in the food log to choose", and the Food log marked the entry "Check this: counted as ...". A second made-up dish with no product online by its name, "smoked brisket hash skillet", was estimated at once by the cloud model (620 kcal, 31 g net carbs), as KI-156 intends.

**Why.** `commands::kits::estimate_unsure` asks the cloud model only for entries the table is unsure of that have no products to pick from online (`e.choices == 0`), on the grounds that a label's numbers are better than an estimate. Until the person picks, though, the number that stands is the table's guess, and for a dish it is far off: asked by hand with "Ask a cloud model for an estimate", the same model said 620 kcal and 70 g of carbs. On a keto day the log showed 0 of 25 g net carbs after a bowl of rice.

**Fixed (2026-12-09, Matt: "go ahead and get the cloud estimate even when a packaged product shares its name").** `estimate_unsure` asks about every entry the table is not sure of (`diet::wants_estimate`), whether or not products online share its name. The answer is entered as an estimate, and the products stay on offer: the entry keeps its count of matching products (`apply_estimate` no longer clears it, and the `pick:` tag is kept for an estimate), the reply adds "One product online also matches "grilled salmon rice bowl": tap it in the food log to use a label's numbers instead", the Food log shows the same under the estimate, and a tap opens the entry with **Keep these numbers** and the products to choose from. Picking a product replaces the estimate. Typing numbers, or keeping the estimate, ends the offer. With the lookup switched off the products are not mentioned and opening the entry sends nothing.

### KI-161 — A repeating reminder asked for in a looser way was hit and miss on the phone's own model (measured 2026-12-09; the measured wordings fixed the same day, one gap open)

The plain ways of asking are read by the app with no model and always work: "remind me every Friday at nine to write the blog post", "remind me to take my pills every day at 8 am", "add ... to my to-do list", "set up a reminder for every Sunday at 6 pm to ...", and a task that says how often with "can you remind me" after it. Anything looser went to the model with the To-do kit's instructions, and there the phone's own model (Sophro 4B) was not steady. Over three runs a case, these moved between passing and failing from one measurement to the next: "I'd like a weekly reminder to write the newsletter on Mondays at 2 pm", "I want to be reminded every day at 8 am to take my vitamins", "I need a recurring reminder to pay the cleaner every Friday at noon". When it failed, the reply said a reminder was set and wrote no line, or said it cannot set one. Seen in the desktop test copy the same day: "I would like a weekly reminder to water the plants on Mondays at 2 pm" was answered "Added weekly reminder to water the plants on Mondays at 2:00 PM." and the list stayed empty. A cloud model passed all of them (57 of 57, three runs each). No run on either model wrote a repeat into a task that had not asked for one.

**Fixed for those wordings (2026-12-09, `kits::reminder_wanted`).** A reminder asked for with other words in front is now read by the app as "remind me" is: "I want to be reminded ...", "I'd like you to remind me ...", "I need you to remind me ...", and "a reminder" asked for as a thing ("I'd like a weekly reminder to ...", "I need a recurring reminder to ...", "can I get a daily reminder at 8 am to ...", "set a nightly reminder to ..."). What "daily", "nightly" or "weekly" says of the reminder goes into the task's words when they do not say how often themselves; "a recurring reminder" for a task that does not say how often is left to the model, which can ask. One plain sentence only: a second sentence or a question inside it leaves the message to the model. Measured after: 57 of 57 cases on the phone's model with the app's reading on, 171 of 171 runs (it was 55).

**Still open.** A wording none of these readings knows still goes to the model, and the phone's model can still answer "Added" with no line, so nothing is added. The way to tell: a reminder that is really set is always followed by "I'll remind you" and the time, which only the app says. A check that replaces such a reply with a plain "nothing was added" is proposed and not built.

One way of asking never reaches the kit at all: a request with none of the kit's own words in it, such as "could you nudge me every Friday at nine to ...". The To-do kit's instructions are sent only with a message that has one of its words (to-do, task, remind, forget, list, errand, chore and a few more), so any model answers that it cannot set reminders. The same holds for a one-time reminder asked that way.

**Until then:** begin with "remind me". **Possible fix, not built:** send the To-do kit with any message that names a day or "every" together with a clock time; it changes which instructions are sent, so it would be measured with three kits on before and after.

### KI-160 — "What time is it?" was answered with the minute before, three times running (Matt, Pixel, by voice, 2026-12-09; the app answers the time and the date itself since the same day, not yet seen on a device; the cause of the stale minute was not found)

Matt, during the ten wakes of the "Hey Zynk" test: "after the first 2, I realized it was saying it was 134, even though it was 135." The thread's own record agrees. Six answers in a row are the same sentence, "It's one thirty-four PM, Eastern time.": three given at 1:34, when it was true, and three at 1:35 (written at 13:35:11, 13:35:38 and 13:35:58), when it was not. The wake word had nothing to do with it: each question was heard and answered.

**What the model was given.** A cloud model (Claude, the phone's setting that day) gets the clock in the first line of the prompt, "Today's date is ... at 1:35 PM EST", worked out afresh for every message (`conversation_engine::build_prompt`). After it come the instructions (about 1,100 tokens), then up to forty turns of the thread, then the memories, then the question. So by the fourth question the last thing above it was three identical answers saying 1:34, and the clock saying 1:35 was several thousand words higher up. (The phone's own model gets the date line directly above the message.)

**Not found by replaying it.** The same prompt was replayed 46 times through the app's own code (`reply_bench`), with earlier answers one minute old: short threads, long ones, the hands-free note, three Claude models, and last a thread of the same shape as the real one (forty turns of the same lengths with made-up text, then the three stale answers). Every answer gave the right minute. Ruled out as well: the kits' text (none is sent for this question and none carries a clock), web search (no sources on the six answers), a memory holding the minute (none does), a retry replaying text, a kept engine, and any cache of answers (there is none). The phone's lines for those answers were not captured: the saved log holds the app's page, not the answers given with the screen off.

**So the cause is not known.** What is known is that nothing the app does checks a spoken time against its own clock, and that a wrong time read aloud with no screen to look at is the kind of error a person catches late or not at all.

**Next:** the clock line handed to the model is written to the log with every answer (built 2026-12-09, `[Engine] Clock in this prompt: ...`), so the next wrong minute shows whether the phone handed over a stale clock or the model ignored a right one. On a phone the line goes to the app's own log file on every path, including an answer given with the screen off, which the phone's system log does not show. So the way to catch it: send "Report a problem" soon after a wrong time; the report carries the last 300 lines of that file. **Built (2026-12-09, Matt: "go ahead and implement the clock so that it answers instantly, time and date").** The app answers "what time is it", "what's the date", "what day is it" and "what's the date and time" itself, from the device's clock, with no model (`clock.rs`), typed or spoken: "It's 3:40 PM.", or by voice "It's three forty PM." and "Today is Wednesday, December ninth, twenty twenty-six." Only the plain question is taken. One with a place or an event in it ("what time is it in Tokyo", "what time is the game") goes to the model as before, and such an answer could still carry a stale minute. Still worth measuring: the date line directly above the question for cloud models too.

### KI-124 — The Ensemble's combined answer said "all models decline" when one model had answered (Pixel, 2026-12-06; fixed on `v1` 2026-12-06; Matt's check pending)

Matt asked a question in Ensemble mode with four cloud models. Three declined it and one answered it. The combined answer, written by the coordinator, declined, and stated as "strong consensus" that all models declined. The dissenting answer was left out of the combined reply; it was only seen because the individual answers are shown beside it. Two causes in `run_ensemble` (`commands/chat.rs`): the coordinator is one of the models in the run, picked in a fixed order (Anthropic, xAI, OpenAI, Mistral, the custom endpoint, a local model), so that model's own rules decide the combined answer; and nothing in the app checks the coordinator's account of who agreed. The same model also decides whether a web search is run, and it ran none; a second run with another coordinator searched and answered from public results. Fix, on his word (`ensemble.rs`): the app itself counts which models answered and which declined, from the wording of each answer, and says so above the combined answer; on Automatic, a model that declined does not write the combined answer when another answered; the coordinator is told that a declined answer is a disagreement to report and never a reason to drop another model's answer; if the combined answer declines all the same, the answer that was given is added under it unchanged; and the person can choose the coordinator in the Ensemble window. Not changed: the coordinator still decides whether a web search is run. Not seen in a live run yet.

### KI-042 — Safety classifier failed on long input and fell back to keyword matching (fixed)
**Status:** Fixed on `voice` (2026-09-11)
**Description:** toxic-bert has 512 position embeddings. Input that tokenised past 512 failed the forward pass ("index-select invalid index 512 with dim size 512"), and the containment layer fell back to keyword-only matching — a degraded check that passed a long message in Guardian mode with `✅ Content allowed`.
**Fix:** token ids and attention mask are truncated to 512 (CLS kept at index 0), so long inputs are classified on their first 512 tokens instead of dropping to keywords.

---

### KI-044 — OpenAI "Pro" models offered in the picker but rejected with 404 "This is not a chat model" (fixed)
**Status:** Fixed on `voice` (2026-09-12)
**Affected:** All platforms; surfaced in ensemble mode, where one failed provider spoils the round
**Description:** The OpenAI model list in Settings → API Keys included `gpt-5.5-pro`, `gpt-5.4-pro`, `gpt-5.2-pro` and `o1-pro`. OpenAI serves those only through its Responses API; every Zynkbot request goes to `/v1/chat/completions`, which answers `404 This is not a chat model`. Selecting a Pro model therefore broke every OpenAI turn with an error that did not say what to change.
**Fix:** the Pro entries are gone from the picker (`APIKeyModal.jsx`), and `openai.rs` maps a Pro id that is still stored from an older build to its chat sibling (`gpt-5.2-pro` → `gpt-5.2`, logged) when the target is api.openai.com. xAI and Ollama-compatible endpoints share that module and are left alone.
**Note:** the second error seen in the same ensemble round — custom endpoint `model 'frozen-14b-pilot-v1:latest' not found` — was the desktop's own custom-model setting, restored from the Linux backup, naming a model the Windows Ollama does not have. Pick a model the desktop has (`llama3.2:3b`) until the Linux blobs are copied over. The same session also changed how phones get their model: the phone used to copy the desktop's model name once at connect time (and again on every key push) and send it with each request, so a change on the desktop did not reach the phone. Now the desktop proxy replaces the model in every request from a paired device with the desktop's current selection, the phone-side model query and the pushing of `CUSTOM_*` keys are removed, and the phone stores only a `desktop` placeholder. The remote device never picks a model.

---

### KI-045 — Selecting text in a modal also selects the page behind it (fixed)
**Status:** Fixed on `voice` (2026-09-12); verify on desktop after the next rebuild, and on Android with the next APK
**Affected:** All platforms; reported from the Ensemble modal on desktop
**Description:** Modal overlays cover the page visually but not for text selection. Dragging a selection past the panel's edge, or pressing Ctrl+A inside it, highlighted the whole chat underneath as well, and a copy took all of it.
**Fix:** `index.css` marks the page unselectable while any overlay is mounted (`#root:has(...)`) and restores selection inside the overlay itself. Class-based overlays (`modal-overlay`, `zfb-overlay`, `kb-manager-overlay`, `kb-selector-overlay`, `graph-modal-overlay`, `onboarding-modal-overlay`) are matched by class; inline-styled overlay roots carry `data-modal=""` (Ensemble, Cost guide, Memory manager, Memory report, Snap-ins, Z chat, ZynkSync, Voice, Setup wizard). Side drawers (history panel, settings sidebar) are deliberately not covered — the chat stays visible beside them, so selecting it is legitimate. New modals must use one of the overlay classes or add `data-modal=""` to their backdrop.

---

### KI-046 — Pull / Stop model failed with "Failed to start ollama: program not found" although Ollama was installed and running (fixed)
**Status:** Fixed on `voice` (2026-09-12)
**Affected:** Desktop (Windows seen; Linux and Mac exposed the same way)
**Description:** Pull Model and Stop Model shell out to the `ollama` CLI by bare name. An app instance launched before Ollama was installed, or from a launcher with a minimal environment, does not have the PATH entry the installer added, so the spawn failed with "program not found" while Ollama itself was serving fine on 11434.
**Fix:** the CLI is looked up on PATH first and then in the stock install locations (`%LOCALAPPDATA%\Programs\Ollama`, `C:\Program Files\Ollama`, `/usr/local/bin`, `/usr/bin`, Homebrew, the Mac app bundle). The error now names the path it tried and suggests a restart.

---

### KI-047 — Confirmation dialogs skipped on Windows: Einstein demo loaded and "Clear All" deleted memories without asking (fixed)
**Status:** Fixed on `voice` (2026-09-12); verified on the Windows desktop dev build, Linux and Android to be re-checked on the next builds
**Affected:** Windows desktop. Linux and Android were unaffected.
**Description:** Every confirmation in the app used the browser's synchronous `window.confirm()`. On Windows the WebView2 engine hands JavaScript dialogs to the host through an event it does not await, so a `confirm()` raised from a click handler returned `true` before any dialog appeared. Only a confirm reached after an `await` (a later check) displayed. Seen 2026-09-12 on a fresh install: loading the Einstein demo skipped its "load this demo?" prompt, and Clear All skipped both of its warnings and deleted 59 memories immediately, stopping only at the conversation-history prompt that comes after the delete call. Linux (WebKitGTK) and Android render the dialog natively, which is why it never showed there. (A dev-build detail seen at the same time, the success notification appearing twice, is React StrictMode double-running effects and is not this bug.)
**Fix:** a shared `confirmDialog()` in `src/utils/confirmDialog.js` wraps the Tauri dialog plugin's native `confirm()`, which shows a real OS dialog from Rust and resolves with the user's actual answer on Windows, Linux, macOS and Android. All 25 `window.confirm` call sites across 10 files now `await confirmDialog(...)`; two handlers (clear conversation, exit onboarding) became async to do so. `dialog:default` in `tauri.conf.json` already grants the permission, so no Rust change was needed. Outside the Tauri shell (plain browser) it falls back to `window.confirm`, which works there.
**Follow-up:** `alert()` uses the same WebView2 path. It carries no return value, so nothing is bypassed, but a sync `alert()` in a click handler may go unshown on Windows. Migrating those to the plugin's `message()` is a separate, lower-priority change.

---

### KI-048 — "Fresh" install inherited old preferences: the uninstaller never removed the WebView profile (fixed)
**Status:** Fixed on `voice` (2026-09-12) for Windows; Linux uninstaller updated on the same reasoning, to be verified on the next Linux boot
**Affected:** Windows and Linux desktop. Android is unaffected (uninstalling the app removes its WebView data).
**Description:** The app's remembered preferences (`zynkbot_voice_input_source`, `zynkbot_preferred_model`, `zynkbot_hey_zynk_enabled`, `zynkbot_tts_enabled`, `zynkbot_keep_screen_awake`, `zynkbot_web_search_auto`, onboarding flags) live in the WebView's localStorage. Tauri keeps that profile in a folder named after the app identifier, `%LOCALAPPDATA%i.containai.zynkbot` on Windows (`~/.local/share/ai.containai.zynkbot` on Linux), not in the `zynkbot` data folder the uninstaller wiped. On the 2026-09-12 fresh-install test the profile from 2026-08-30 survived, so the new install started with dictation set to OpenAI (chosen before Windows had Vosk) and the preferred backend already "custom", silently invalidating the new-user test.
**Fix:** `uninstall.bat` "Delete ALL data" now removes the WebView profile as a third location and names it in the prompt; `uninstall.sh` does the same. Until an install is redone, the folder can be removed by hand with the app closed.

---

### KI-049 — A stated fact was "extracted" but no memory was created: strict marker parsing + prompt heading echoed by small models (fixed)
**Status:** Fixed on `voice` (2026-09-12); verify on desktop with a small local model and on the next APK
**Affected:** All platforms; most likely with small local models (3B class), which the phone relies on
**Description:** "I have a dog named Mike" with llama3.2:3b produced `FACT EXTRACTION:` on one line and `Albert has a dog named Mike.` on the next. The prompt's own section heading was "PART 1 — FACT EXTRACTION:", so the model echoed the heading as its label instead of the required `MEMORY_EXTRACT:` marker. The parser accepted only a line beginning with the exact marker, found nothing, and no log recorded the miss; the display stripper hides only the exact marker, so the model's heading leaked into the visible reply and looked like a successful extraction.
**Fix:** (1) prompt headings no longer resemble output labels ("HOW TO SAVE PERSONAL FACTS", "PART 1 — MEMORY_EXTRACT") and both prompt variants state that no other label or heading may be written; (2) the parser tolerates markdown wrappers, a space for the underscore, the echoed headings, a bare heading with the fact on the next line, and hides every consumed line from the display; (3) a warning is logged when a heading appears with no fact after it. Also: the sync-tombstone path now removes the Einstein demo persona when it empties the device, matching Clear All.

---

### KI-025 — LLM responses are not streamed; nothing appears until the full response arrives (fixed)
**Status:** Fixed. Streaming has been in place since the pure-Rust backend landed: the backend emits a `stream-token` event per token (`response_sink.rs`) and the chat listens for it (`App.jsx`). Confirmed end to end in a tester's problem report 2026-09-22, where an OpenAI reply streamed on a Pixel 7a. This entry was simply never updated when the work shipped; the text below describes the old behavior.
**Affected:** All platforms, all backends
**Description:** Asking for a long answer produces no visible output until the entire response has been generated. The response should begin rendering as soon as the first tokens are available.
**Fix target:** Use `stream: true` for API backends (Claude, OpenAI, Grok) and llama.cpp's streaming generation callback for local and Ollama backends. This is a transport and rendering change only — it does not touch the memory graph, contradiction detection, or wake-word logic.
**Impact:** Perceived responsiveness. On a long answer the app currently looks frozen, which is the single most visible weakness in normal use. Also compounds KI-026: with no streaming and no stop control, a long spoken answer cannot be interrupted or previewed.

---

### KI-026 — No way to stop speech or output once it starts; Clear should become Stop (fixed)
**Status:** Fixed on `voice` (build21) — Stop halts native speech, OpenAI TTS and text output; tapping the Z overlay cancels a hands-free turn
**Affected:** All platforms; most acute on Android with TTS enabled
**Description:** Once Zynkbot begins speaking a response there is no control to stop it. The existing TTS-stop work is not reachable from the UI in normal use.
**Fix target:** Replace the Clear button with a Stop button that halts speech and text output together. Clearing is already covered by the new-conversation button next to the history control, so the Clear button is redundant and its position is the natural home for Stop.
**Impact:** A long spoken response has to be waited out. Reported directly by the maintainer during device testing, 2026-09-01.

---

### KI-027 — Hands-free "set a timer" is confirmed aloud but no timer is set (fixed)
**Status:** Fixed on `voice` (build26) — `VoiceCommands.kt` parses timer/alarm/stopwatch before the model and fires the `AlarmClock` intent; confirmation is spoken only after the clock app accepted it
**Affected:** Android, hands-free ("Hey Zynk") path only
**Description:** Asked hands-free to set a timer, Zynkbot replies with a spoken confirmation including the correct end time, but no timer exists and nothing happens when the time arrives. The in-app dictation path recognizes timer, alarm and stopwatch requests (`parseVoiceCommand` in `useVoiceSession.js`) and hands them to the clock app through `VoiceCommandBridge`; the hands-free path (`ZynkAssistantSession` / `WakeWordService` → `NativeVoiceAnswerer`) sends the transcript straight to the language model, which has no clock and invents the confirmation.
**Fix target:** Port the command parser to Kotlin and run it before the model on the hands-free path; fire the `AlarmClock` intent from the session, and speak a confirmation only after the clock app accepted it, otherwise say it could not be set.
**Impact:** A confidently wrong answer about a timer is worse than no answer. Reported by the maintainer during device testing, 2026-09-04.

---

### KI-029 — Whisper invents words in silence
**Status:** Open — known behavior of the Whisper model; mitigated downstream  
**Affected:** Hands-free turns with the OpenAI Whisper dictation engine selected  
**Description:** When the wake word fires and nobody speaks, Whisper sometimes returns a short phrase from nowhere ("Thanks for watching!", "Bye.", "Wow.", observed 2026-09-09). The word gate, the strict-mode shape test and the model's NO_QUERY instruction catch these, so nothing is answered, but a phantom transcript can appear in the log.  
**Fix target:** discard a Whisper transcript when the recorder measured no speech above the noise floor, or when the result matches Whisper's known filler phrases.

---

### KI-030 — Sync and cloud backup do not carry the new memory fields (sync fixed) (fixed)
**Status:** Sync fixed on `sync-rebuild` 2026-10-01 (`e1bc0ec`, b12): the sender reads every column at send time, so tags, provenance and new columns travel. The cloud backup still carries its own field list (title, content, source, session, namespace, flags, entities, event type, original text, created_at, embedding); since 2026-11-09 it also carries the relationship links, each end named by the hash of its memory's text, put back on restore between the memories that are there and sent on to the peers. Still not in the backup: tags, sentiment, event_date, the enrich-only entities rows.
**Affected:** Multi-device users; anyone restoring a backup  
**Description:** Migration 0011 added `tags`, `sentiment`, `event_date` use, and the `memory_entities` table. ZynkSync's memory payload and the R2 backup export were written before them and do not include tags or entities, so a memory arriving on a second device or restored from backup loses them.  
**Fix target:** extend `SyncMemory` and the backup export/import to carry the new columns and the entities rows; part of the outbox refactor.

---

### KI-031 — Ensemble replies never carry the knowledge-base note
**Status:** Open  
**Affected:** Ensemble mode with the KB button on  
**Description:** The single-model path shows a header note when the KB search found no real match (see kb_prompt.rs). The ensemble path uses the same prompt wording but never sets `kb_note` on its reply, so an ungrounded ensemble answer shows no note.  
**Fix target:** thread the KB outcome through `run_ensemble` into the synthesised reply's metadata.

---

### KI-032 — Mic-button dictation is recorded as typed
**Status:** Open — cosmetic  
**Affected:** The `input_mode` column added in migration 0011  
**Description:** Messages are recorded as `hands_free` or `typed`; text dictated with the in-app mic button is indistinguishable from typed text because the page does not tell the backend which it was.  
**Fix target:** pass an `input_mode` from the page when the message came from VoiceButton.

---

### KI-033 — Tapping a tag in About me filtered nothing (fixed)
**Status:** Fixed on `memory` (2026-09-09)  
**Description:** The Memory Manager's list query did not include the new `tags` column, so the tag filter fell back to a text search and matched nothing. The query now returns tags.

### KI-073 — A phone whose API key was typed in by hand failed every typed message (fixed)
**Status:** Fixed on `v1` (2026-09-22), shipped in the republished 0.9.6-beta3. Reproduced on a wiped OnePlus with a hand-typed OpenAI key and verified from the log (`Backend: local` → `Falling back to: openai` → streamed reply).
**Affected:** Any phone set up on its own, with a cloud API key entered by hand and no paired device. Found by a tester on a Pixel 7a.
**Description:** A fresh install starts with `local` as the model choice and the page persisted it before any key existed. On a phone there are no local models, so every typed message failed with "API error: Local models not supported on Android", while "Hey Zynk" answered normally because the hands-free path already falls back to a provider that has a key. The model picker showed the OpenAI entry, which made the stored value invisible to the user. Devices in testing never hit it because a key *pushed* from a paired device triggers a model-list refresh that replaces the placeholder; a key typed by hand does not.
**Fix:** two parts. In `commands/chat.rs`, a local backend that cannot load is treated like a provider with no key, and `get_best_available_backend()` now falls through to any API provider with a key (custom endpoint, then a downloaded model, then Anthropic, OpenAI, xAI, Mistral) instead of returning nothing. In `App.jsx`, Android no longer persists the `local` placeholder. The Rust half is the important one: it does not depend on what the page has stored.

---

### KI-034 — The GitHub Actions Android release job has never worked (fixed)

**Status:** Fixed 2026-09-09 — workflow rewritten (the Android job runs `tauri android build`, both desktop jobs get the Vosk library, Windows ships NSIS only, and the workflow can be run by hand without a tag); manual run 34419918942 on `voice` was green on all three jobs  
**Description:** `.github/workflows/release.yml` (job `release-android`) runs `./gradlew assembleArm64Release` directly in `gen/android` without first running `tauri android build`. Gradle's `settings.gradle` applies `tauri.settings.gradle` unconditionally, and that file, `app/tauri.build.gradle.kts`, `app/tauri.properties` and `assets/tauri.conf.json` are generated by the Tauri CLI and gitignored, so on a fresh checkout Gradle fails at configuration time. The job has also never actually run: at the last tagged release (`v0.9.5-beta1`) both desktop jobs failed and the Android job was skipped.

**Effect:** no Android artefact is attached to GitHub releases by CI. The Google Play AAB and the tester APKs are built locally (`zynkbot_rust/CLAUDE.md`). **Fix:** replace the `gradlew` step with `npm run tauri android build -- --aab --target aarch64` (which generates the missing files and runs Gradle), and repair the desktop jobs the Android job depends on.

---

*Last updated: 2026-11-17*
