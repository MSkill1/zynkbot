# Zynkbot Feature Notes (for developers)

**The design notes behind each feature: what was built, when, why, how it was measured, and where it is in the code.**

This is the text that was the Features Guide until 12 December 2026. The guide for users is [FEATURES.md](../FEATURES.md). This file is not shown in the app.

---

## Core Features

### 🧠 Persistent Semantic Memory

Zynkbot uses a local SQLite database for persistent, semantic memory that learns and grows over time.

**How it works (since 2026-10-24):**
1. After each reply, Zynkbot decides whether your message held a personal fact: a cloud model says yes or no in a hidden line at the end of its reply; a local model is asked directly in the next step
2. On yes, a separate background call lists the facts in the message, up to three on the device and up to eight from a cloud model, each with a title and the date it happened when you said one. Each fact becomes its own memory, written in the third person in your own words; your message is kept with it as what you said, never stored as a memory by itself
3. Each memory is embedded as a 384-dimensional vector and stored in a local database on your machine; a third call links it to the memories it updates, contradicts or relates to, and facts from one message are linked to each other
4. Retrieved via semantic similarity and entities when relevant; facts that came from one message are shown to the model together with what you said
5. Transparent recall: see exactly which memories influenced each response

**Memory Types:**
- **User Memories**: Your personal conversations and preferences
- **Foundational Memories**: System-level knowledge about Zynkbot (searched when your question is about Zynkbot itself: the word Zynkbot or a feature name such as ZynkSync, ZynkLink, Memory Manager, Ensemble, Knowledge Base or Hey Zynk, and dictation's "zinc" spellings). Since 2026-10-26 the built-in user guides are indexed on the device and searched the same way, and they are the main source for such questions.
- **Knowledge Base**: Documents you import (text files, markdown, JSON, code, PDF, HTML, Word .docx and .doc) for RAG retrieval — stored separately from personal memories.

**Features:**
- ✅ Remembers context across sessions
- ✅ Learns your preferences over time
- ✅ Editable/deletable memories
- ✅ Foundational knowledge seeding
- ✅ No cloud dependency
- ✅ Verifiable recall (UI shows exactly which memories influenced each response)
- ✅ **Remember: command** — start a message with `Remember:` and everything after it is saved word for word. Such memories are marked when stored (since 2026-09-09): the Memory Manager has a **Remembered on request** checkbox that shows only them, and the About me report opens with a **You asked me to remember** section, newest first, 20 at a time. The automatic "is this worth keeping" decision still runs, but its answer is overridden, and the memory is stored even when it contradicts an existing memory (the older memory stays and can be resolved or deleted in Memory Manager). **This also overrides the conversational model.** The text after `Remember:` is routed straight to storage by Zynkbot's own pipeline — it does not depend on the language model agreeing to it. If the model declines the request in its reply (a cloud model applying its provider's safety behavior, for instance), the memory is still stored, because your data is governed by you, not by the model's judgment. The model can advise and warn in its response; it does not get a veto over what you choose to store. This matters most in **Sovereign mode**, where the intent is a companion that does what you tell it with your own information; if a particular model refuses too readily for your liking, choosing a less restrictive model changes the *conversation*, while `Remember:` guarantees the *storage* regardless of model. **Do not store passwords or API keys with `Remember:`.** A memory is recalled into the prompt context and sent to whichever model backend is active, so a secret saved this way can leave the device with the next question that recalls it. A dedicated encrypted vault snap-in, walled off from memory, is on the roadmap for exactly this. The keyword is case-insensitive (`remember:` and `REMEMBER:` work). It works by voice too: say "remember colon" followed by the fact, whether dictating into the app or hands-free after "Hey Zynk". Offline dictation often mishears "colon", so "remember colin", "collin", "cohen", "colan", "call and", "call in" and "call on" are accepted in the same position, provided a space or punctuation follows ("remember colonial history" and "remember cohen's birthday" are ordinary messages).
- ✅ Search by content or namespace

**Memory stays local**

---

### 🧰 Kits (first build 2026-11-27: Grocery and Kitchen)

**Since 2026-12-26 the kits act by a short list of fixed commands and in their own windows.** No kit's instructions go with an ordinary message, and the app itself carries out six sentences (CHANGELOG.md, the entry of that day). What follows describes the kits as they were built, by plain sentences in the conversation; that path is kept whole behind `kits::BY_SENTENCE_IN_APP`, which is off. The guide for users, [FEATURES.md](../FEATURES.md), describes the app as it is.

A kit is a packaged, opt-in use of the memory system built around one everyday job. It is data, not code: a block of standing instructions added to the prompt while the kit is on, a memory namespace of its own, a few opening questions, and a window of its own, opened from the **Kits & snap-ins** button by the message box (until 2026-12-07 a kit had two or three ready-made buttons in a row above the message box). A kit has no permissions and nothing leaves the device; what it tells Zynkbot is shown in full on the Kits page.

**Some kits and snap-ins are paid, and none of them is needed to use Zynkbot.** Memory, sync, voice, the knowledge base and everything else in this guide are free, and so are the To-do list and the Grocery kit. A paid kit or snap-in is an extra: the app says what it is for and what it costs before you switch it on, and the money pays for the work on Zynkbot.

**How you use one:**
- **Turn it on** from the Kits section in System Controls (between Knowledge Base and Snap-ins; a snap-in such as Diet is switched on the same way on the Snap-ins page). A paid kit or snap-in is free for 7 days from its first switch-on (2026-12-06): no card, no account, one trial across your paired devices, and no day is counted while the store is not open. The kit asks its opening questions once, in place; the answers can be changed later from the row.
- **Turn it off** and its instructions and its entry under **Kits & snap-ins** go away immediately. Its memories stay.
- **Forget everything from this kit** deletes every memory in the kit's namespace, on every device.

**Caught by the app, not left to the model (2026-12-06).** With the Grocery kit on, "we're out of X", "we ran out of X" and "I'm out of X" add X to the list even when the on-device model writes no line for it (on the bench it answered "we're out of chicken" with a remark in two of three kit set-ups); a question ("are we out of milk?") and "out of time" add nothing. With the Diet snap-in on, a food in today's log that the message takes back by name ("I didn't actually have the hash browns") is removed even when the reply has no line about it.

**The grocery list, read by the app for a model on the device** (2026-12-09; `kits::asks_about_grocery`, `kits::grocery_reading`, the block after the To-do one in `commands/chat.rs`). Asked "what's on my grocery list" with milk and coffee on it, the phone's own model answered with the kit's example lines, which the app does not apply, so the person was told "Sorry, I lost my thread there"; or it read out the example's milk and bananas as if they were on the list. Typed, four ways of asking, three runs each: 5 of 12 replies right in one measurement, and none of 12 in a second the same evening with the same four in the standard set. So with a model on the device the app reads the list itself, with no model call, as it has done for the To-do list since 2026-12-06: "3 things on your grocery list: Carrots; Milk, 1 gallon; Coffee.", in the order of the store's sections, with what is already checked in the store named apart ("Already in the cart: Eggs."), or "Your grocery list is empty." Only a question for the whole list with nothing else named: every word of the message is one of the few such a question is made of (`GROCERY_ASK_WORDS`), so "is there milk on my grocery list", "what's on my grocery list for the party" and "how do I read the grocery list" go to the model. A cloud model reads the list right and is still asked (Claude and GPT, twelve list questions on made-up lists, three runs each: 12 of 12 cases each). A question about one thing on the list is left to the model, and with a model on the device it changes nothing (`kits::drop_grocery_lines_on_a_question`): "did I put bread on my shopping list" came back from the phone's model as an add line and nothing else in three runs of three, which the app would have answered "Added bread to your grocery list"; such lines are dropped, and a reply that was nothing else becomes the list read out. What that model says about the list in its own words is still unreliable (KI-171). In the reply bench the four typed cases `w01` to `w04` and the spoken `h100` are answered the same way (`reply_bench::the_app_reads_the_grocery_list_only_where_the_sets_ask_for_the_whole_list` checks that no other case changes hands).

Food that went bad counts as out (Matt, 2026-12-06): "the chicken went bad", "I was wrong, the chicken is bad", "the milk has spoiled", "I threw out the lettuce" add the food to the list. Because those words are said of many things, the thing must be a food the app's food table is sure of ("the weather is bad" and "I threw out my back" add nothing). On the phone's voice path these checks read the person's words alone; until 2026-12-06 they also read the hidden hands-free preface and so never fired there.

**Only the kits a message could be for are sent** (2026-12-07; `kits::route_kits`). Until then every kit that was on put its instructions in front of every message: about a thousand words with Grocery, Kitchen and Diet on, read by the phone's model before "what time is it". Now each kit's file says when it is sent (`route`): a list of its own words, example sentences, and the kits that must come with it (Kitchen brings Grocery, whose change lines its instructions use). A kit is sent when the message says one of its words; or names something the kit holds (an item on the list, a dish, a food logged today); or is closer in meaning to one of the kit's example sentences than to any of fifty sentences of ordinary talk, by the sentence model that already runs for memory search (a difference, because with that model two unrelated sentences already score about 0.5); or when one of the person's two messages before was the kit's, so "and a dozen of those" stays with Grocery. It leans toward sending: a wrong yes costs what every message used to cost, a wrong no means the kit does not hear the message. If the sentence model cannot run, every kit is sent as before. A kit with no `route` is always sent. The To-do kit has words and tasks only, no example sentences: a task can be about anything, and "my sister has to renew her passport" sat close enough to its examples to be sent and added. Measured on the phone's model (`labs/reply_bench`, three runs a case; figures in `docs/BENCHMARKS.md`): of the kits a message needs, 132 of 132 are sent, 19 of them by the sentence model alone; with four kits on, ordinary messages that are for no kit went from 50 of 60 passing to 54 of 60, the same in each of four runs; the kits' own sets did not move beyond the run-to-run spread. The log line `[Kits] sent: … ; not sent: …` gives the reason for each. The sentences every message is compared with are computed once per device and kept in `kit_routing_vectors.json` in the app's data folder (`kits::warm_routing`; on the Pixel computing them took 51 seconds beside the rest of a start); until they are ready every kit is sent, so no message waits for them. Routing computes no vector of its own for a message: on a phone the sentence model takes most of a second a sentence, so the chat path hands over the vector it already computes for memory search (`kits::remember_vector`), and a message before this one is scored only if its vector is still held from this run of the app.

**The Kitchen since 2026-12-20: its window first** (Matt: "not everything in a snap-in or kit needs to have a voice command"; the three CHANGELOG entries of that day). Three things changed, and they overrule the older paragraphs below wherever those describe a sentence the app reads. (1) **What can I make tonight?** and **Something else** are buttons that send a request of their own: the kitchen as it stands, how the person eats, and a request for three meals, with no memories, no earlier conversation and no other kits. Nothing a model proposes goes on the Grocery list. The same question typed or spoken is an ordinary message. (2) After a meal made from a recipe the Kitchen asks "Save this to your recipes?" (Save as it was, Save with a note, No); a note becomes the recipe's last line. The question "How did it go?" with Good, OK and Not again is gone, and Zynkbot is no longer sent the list of past dishes. (3) The app no longer reads these sentences before a model is asked: saving, showing, listing and renaming a recipe; putting a thing into the freezer, taking one out and freezing the rest of a dish; adding a thing to the kitchen; "we finished the brisket"; meal prep asked in other words than the button's. The window does each of them, and such a sentence is an ordinary message to the model. What stays by sentence: "we're out of eggs" (which also takes a thing out of the freezer), questions about the kitchen and about a saved recipe, and changing a recipe ("make that keto"). A sentence that asks for a recipe to be saved gets the app's line "Nothing was saved just now. To keep a recipe, tap Save recipe under it."

**Leftovers** (2026-12-07; `meals.rs`, `Meal.until`). A dish in Meals you made counts as food in the fridge for four days after it was made, and the kit's block tells the model so ("Leftovers in the fridge, to eat or to use: brisket (made Sunday)"), so "what can I make" counts them, as the week plan did while it was on; Matt's week plan had called a brisket "off the list" while he had plenty left, because the kitchen only knew what was bought in the last two weeks. Under the dish in the Kitchen window, "Leftovers, clears Thursday" is a tap with three choices: keep ten more days, keep until told, finished (Matt: "wherever you say clears in 4 days, I can tap it and say keep, or I can tap it and say keep 10 days"). Until 2026-12-20 "we finished the brisket" and "the chili is all gone" did the same by voice with no model call, and "I have leftover brisket in the fridge" put it on the fridge list (KI-131); since that day both are done in the window.

**Meal prep, in the Kitchen kit** (2026-12-18; `prep.rs`, `utils/mealPrep.js`, the foot of `KitchenModal.jsx`). It stands where Plan my week stood. The window's Meal prep button closes the window and sends one sentence, `prep::ASK` ("Help me meal prep from what I have."); a short typed or spoken request that says "meal prep" or "batch cook" is read the same way (`prep::asked`), and a report of having done it is not. The Kitchen kit's block then ends with a note sent with that message only (`prep::SUGGEST_NOTE`): two or three dishes that freeze well, mostly from what is in the kitchen, liked dishes first, each with what it uses, what would have to be bought and about how many portions a large batch makes, no recipe yet and no change to the grocery list. Whatever lines the reply writes, the app drops the ones that would change a list (`prep::suggestions_only`). The next message, when it is short, gets a second note (`prep::PICK_NOTE`): if the person is choosing one of the dishes, give its recipe for the large batch and say what is missing. When that reply is a recipe the app keeps one row for the picked dish (tags `prep` and `day:YYYY-MM-DD`; the title holds what the person said and the recipe's opening lines), and tells the model nothing of it. The Kitchen window reads those rows (`kitchen_prep`). A dish added under Meals you made, made today or yesterday, that is a picked dish (`prepFor` in `utils/mealPrep.js`: it shares a naming word with what the person said when picking, or its whole name is within the picked dish's words; a word shared with the recipe's name alone is not enough, so "Beef tacos" is not the beef chili), is asked about at the top of the window after the "What is left?" list: "How many portions went in the freezer?", with a number and None. The number goes into the freezer's list under the dish's name (`kitchen_prep_frozen`, `prep::frozen`), the leftovers in the fridge stay, the dish is noted as frozen for that making (`Meal::frozen`, the tag `frozen:<day made>`, so that no device then asks whether making the dish used up those portions), and the row goes; None puts nothing in and the row goes all the same. Both this question and the "What is left?" list (one question for each thing, "Did that use up your ...?", until 2026-12-19) belong to a making: they are asked of the newest dish made today or yesterday whether or not it was rated before, and the answers are kept by the dish and the day (KI-217). A row never answered goes after ten days. Nothing was added to the instructions the kit sends with every message. With a model on the device both messages get the Kitchen kit alone, settled by the app with no question to the model (`kits::one_kit_start`). Measured with the Kitchen bench, cases k23 to k25.

**Plan my week, in the Kitchen kit** (2026-12-07; promised for beta 3; `meals.rs`, the `This week` section of `KitchenModal.jsx`). **Set aside on 2026-12-18 at Matt's word, and kept: switched off by `meals::WEEK_PLAN_IN_APP` and `utils/weekPlan.js`, its tests still running with the switch on; see ROADMAP.md, "Planning your week in terms of food". What follows describes it as it was.** The Kitchen window's first section, This week, shows today and the seven days after it. Tap Plan my week and the question goes to Zynkbot with the Kitchen kit: the model gives one dinner for each of the next seven days, the dishes the person liked first (Meals you made, never one marked Not again), then one or two new ones from what is in the kitchen, within how they eat. It writes the plan as one change line per day, `[kit:kitchen plan | Monday | chili]`, which the app stores as one row a day in the kit's namespace (tags `plan`, `day:YYYY-MM-DD`); the reply says the plan is in the Kitchen window. A dish typed on a day in the window plans it by hand; a day gone by is dropped. Made it on a day moves the dish into Meals you made, where the next visit asks how it went. The planned dinners are in the kit's block on every message ("Dinners planned: Monday chili; Tuesday tacos."), so "what's for dinner tonight?" is answered from the plan; the planning instructions themselves are sent only when the message asks for a week of dinners (`meals::plan_asked`), to keep the phone's prompt short. Measured on the phone's model with the Kitchen bench (`labs/reply_bench/cases_kitchen.json`, k13 and k14).

**Recipes, in the Kitchen kit** (2026-12-09; `recipes.rs`, the `Recipes` section of `KitchenModal.jsx`; KI-170). Matt: "we need a recipe section for the kitchen ... if it's good, I'd like to be able to save it as a recipe." The same day, far down a long thread, he asked for two recipes to be saved; the model said they were, and nothing was kept. From 2026-12-09 to 2026-12-20 the app itself read "save that as a recipe" and its variants before any model was asked, and renamed the newest one on "call it Sunday chili"; those sentences are gone (see the paragraph on the Kitchen since 2026-12-20). Now a reply that reads like a recipe (amounts with their measures, cooking words, a time or a heat, the headings recipes carry, or a list with numbered steps) shows two buttons under it while the Kitchen kit is on, **Save recipe** and **I made it** (`RecipeButtons.jsx`, `recipes::save_reply`). Save recipe keeps that reply word for word and answers "Saved as a recipe: Chili. It is in your Kitchen, under Recipes."; I made it keeps the recipe as well and puts the dish under Meals you made. The name is the dish the reply names or the person had asked a recipe for, else "Recipe of December 9". The same text twice is one recipe, and a name already taken is never overwritten: the new one is "Chili 2". A recipe is a row in the kit's namespace (tags `recipe`, `saved:YYYY-MM-DD`; the name is the title, the recipe the content), so it syncs, is in the backup, stays out of the Memory Manager and out of recall, and goes with "Forget everything from this kit". The Kitchen window's Recipes section lists the names; a tap opens the text as saved; Change edits the name and the text; Remove asks first; Add a recipe takes one pasted or typed. A dish under Meals you made that has a recipe shows a Recipe link that opens it in place. Until 2026-12-20 the app itself answered "show me the chili recipe" with the saved text and listed the names for "what recipes do I have?"; now such a question goes to the model, which is handed the recipe's text when the message says its name (below). A cloud model is told the names with the kit's lines (the twelve newest: "The user's saved recipes: ... When they ask what to make, suggest one of these first if the kitchen has what it needs."). The on-device model is told the names alone, and only when the message says "recipe" or "recipes": told them when asked what to make, it said the kitchen held a saved recipe's ingredients when it held none, and with the names in every Kitchen prompt it read them out as the kitchen's contents (reply bench, 2026-12-09), so every other Kitchen prompt it reads is what it was before recipes. For either model a message that says a recipe's name (its whole name, or two of its words side by side) gets that recipe's text last before the question, as a dish's note is; the phone's own model gets the first 1,500 characters of a long one and is told where the rest is. A kitchen with no recipes sends either model exactly what it sent before. Until 2026-12-20 a cloud model was given a block form for saving several recipes at once (`[kit:kitchen recipe | name]`, the recipe, `[kit:kitchen recipe-end]`); that form is gone, and such marker lines in a reply are not shown and keep nothing. With any model, when a message asks for a recipe to be saved, the app adds under the reply "Nothing was saved just now. To keep a recipe, tap Save recipe under it.", unless the reply names the button (`recipes::NOT_KEPT`). Measured with `labs/reply_bench/cases_recipes.json` (the phone's model) and `cases_recipes_cloud.json` (the block form, on a cloud model). A recipe written out again with other markup is the one already kept (`recipes::kernel`, 2026-12-09): in a test copy the soup kept by "save that as a recipe" came back from a cloud model for "save both recipes" without its heading line and was kept a second time as "... 2"; two texts with the same words and numbers, whatever the heading, bold marks and spacing, are now one recipe, and the app answers "Already saved". Another amount is another recipe.

**A reminder counts from when you asked** (2026-12-07; `kits::apply_actions_at`). "Remind me in 2 minutes" used to count from the end of the reply, so a slow model made the reminder late by the length of its answer. The time the message arrived is taken at the start of the request and handed to the to-do kit.

**The plain ways of asking for a task are done by the app** (2026-12-07; `kits::todo_asked` in `chat.rs`, before any model call). "Remind me to call the plumber", "add call the plumber to my to-do list", "put X on my to-do list" and "don't let me forget to X" add the task at once, with no model, and answer "Added call the plumber to your to-do list." with the reminder note when a time was said. Since 2026-12-09 the time, or how often, may come first ("remind me at 3 pm to call the vet", "remind me every Friday at nine to write the blog post"), "set up a reminder for every Sunday at 6 pm to call my mom" is read the same way, and so is a task that says how often with "can you remind me" after it ("I need to walk the dog every weekday at 7:30, can you remind me"). Asked those two ways, the phone's model had answered "I can't set up reminders or alarms", or "Added walk the dog every weekday at 7:30 to your to-do list." with nothing added (`kits::when_first`, `kits::alarm_task`). A reminder asked for with other words in front is read the same way too: "I want to be reminded every day at 8 am to take my vitamins", "I'd like you to remind me to ...", "I'd like a weekly reminder to write the newsletter on Mondays at 2 pm", "I need a recurring reminder to pay the cleaner every Friday at noon" (`kits::reminder_wanted`, KI-161); "daily", "nightly" and "weekly" said of the reminder count as how often. Matt: "I don't have any problem with having the user begin with a command phrase like add to the to-do list, if that makes it easier." Anything said more loosely ("I should really call the plumber this week") still goes to the model with the kit's instructions. The reply is logged with the backend `todo`, like the list question.

**Grocery items and To-do tasks are not memories** (2026-12-07; `kits::SHOWN_AS_MEMORY`). Matt found "Cheese" and "Cheddar sliced" in the Memory Manager: a list item and one taken off the list, read as memories about cheese. The Grocery list's items had been shown there by a decision of November. Now every kit's rows stay out of the Memory Manager, Recent Memories and recall, as the food log, the scanner's names and the Kitchen's dishes already did; each belongs to its own window, and the kit's instructions carry the list to the model. A memory *about* groceries made in conversation is still a memory.

**A reply that copies a kit's example changes nothing** (2026-12-07; `kits::mend_copied_reply`). With two kits' instructions in the prompt the phone's model sometimes answers with the kit's own worked example: "remind me to take the chicken out of the freezer at 4" came back as the To-do example's passport in two runs of three. A change line that repeats a line of its kit's example under a message that says nothing of that item is not applied, a reply that reads the instructions back is not shown, and the plainest ways of asking for a task ("remind me to …", "add … to my to-do list", "don't let me forget to …") are read by the app itself when the reply added nothing.

**The To-do list** (2026-12-06) is the one kit that is on from the first day, before anything else is switched on, so the **Kits & snap-ins** button always has something behind it. "Add call the dentist to my to-do list" or "remind me to renew my passport" adds a task; "I called the dentist" or "the passport is done" checks it off; "take the water bill off my to-do list" removes it, said back with the way to undo it. Its entry under **Kits & snap-ins** opens the list: a checkbox per task, Done with Put back and Clear done, and Taken off the list kept for a week. A task is a memory in the `todo` namespace, so the list is the same on paired devices. No dates or alarms in this first cut. **A task with a time reminds** (2026-12-07): "walk at 1 pm today", said or typed, is the task "Walk" with the tag `due:<seconds since 1970>` on its row. The time is read by the app (`todo.rs`: clock times with or without am and pm, noon, "tomorrow at 9", weekdays, dates, "in 20 minutes", and dictation that spells numbers out), from the task's words or from the message that asked for it; the model is not asked, having no clock. The reminder is never stored on its own: each device works out its reminders from its own copy of the list (`todo::due_tasks`), the phone as an exact alarm of Zynkbot's own (`ZynkTimer.syncReminders`, handed the list by Rust after every change and once a minute, so a task that arrives by sync rings too), the computer as a timeout while the app is open (`zynkTimer.js`). Ticking the task, taking it off or "Clear time" in the window removes the reminder for that reason alone. On the phone it rings like an alarm with "Reminder: Walk" on the Stop page over the lock screen and leaves a notice behind. Three things are decided by the app and not left to the model: its instructions are added to the prompt only with a message that could be about a task (it names the list, a task or a reminder, or shares a word with a task on the list), so everyone who never uses it pays nothing for it; "what's on my to-do list?" is answered by the app reading the list, with no model call (asked in a test, the phone's model read back a task that was not on the list), and any other question touching the list changes nothing, whatever the model writes; and "done" or "remove" finds a task by its words when exactly one task fits ("the passport" for "Renew my passport"). It can be switched off on the Kits page like any kit.

**A task that comes back** (2026-12-09, Matt: "remind me every Friday at nine to write the blog post"; `todo.rs` `Repeat`, `kits::read_task`). Say how often with a clock time and the task repeats. Understood: every day or daily; every morning, afternoon, evening or night; every Friday; days named together ("every Monday and Thursday", "every Monday to Friday", "Fridays"); every weekday; every weekend; every week on Friday. Since later the same day (Matt: "go ahead and add monthly, yearly, and every other week repeats"; `todo::Period`): every other week with its day ("every other Friday", "every two weeks on Friday", "biweekly on Fridays"); every month on a day ("every month on the 1st", "on the 15th of every month", "monthly on the last day"); every year on a date ("every year on March 3", "yearly on the 3rd of March", "every March 3rd"). It is one task, the same on every paired device. Its row carries the tag `repeat:fri@09:00` (days of the week and a local clock time) beside its `due:` tag, and the list shows "every Friday at 9:00 AM" under it. The other ways are tagged `repeat:other0:fri@09:00`, `repeat:monthly-1@09:00` and `repeat:yearly-03-03@09:00`; a build from before them reads such a tag as no rule and keeps the task with the one time in `due:`. It rings at each of those times the way a task with a time does. Check it, or say it is done, and it waits under **Comes back** until its next time, when it is on the list again; checked before it rang, it skips that ring. **Stop repeating** keeps the task and ends the repeat; the ✕ takes it off like any task. No button makes a repeat: it is made by words only.

**The reminder form** (2026-12-10, Matt: "Voice commands should be the secondary way of creating repeating reminders. You should be able to go in and create a reminder and select, like you do in a scheduling app, how often you want it to repeat, some notes to go along with it, what you want the reminder to say when it's spoken"; `ReminderForm.jsx`, the command `todo_save_reminder`, `kits::save_reminder`). **New reminder** in the To-do window opens a form: the name, a day, a time, **Repeat** (does not repeat, every day, every week or every other week on chosen days, every month, every year), **Notes**, and **What it says aloud when it rings**. The pencil on a task opens the same form on that task, which is also how a repeat is set again after "Stop repeating". The form hands Rust plain fields and the name is never read for a time: "Meet Ana at 5" typed there keeps its words. The rule is the same `repeat:` tag the spoken way writes, so the two ways make the same task; with a rule, the day chosen is the first day it may ring. Two new tags on the row, which travel to the other devices like the rest: `note:` (at most 500 characters; shown under the task, on the phone's alarm notice and its page over the lock screen, and on the computer's reminder line) and `say:` (at most 200; spoken at the ring in place of "Reminder: <task>." on the phone and the computer, while the screen still shows the task). A device on an older build ignores both tags and keeps them. Not done: notes and the spoken line cannot be set by voice, and the list read aloud does not read the notes.

Nothing is written when a ring goes by. Each device works the next ring out from the row and its own clock (`todo::next_ring`: the moment in `due:` while that is ahead, and after that the next time the days and the hour come round). So two devices cannot roll the task forward against each other, a week nobody answered leaves one task and not two, and a device that was off for two weeks rings once, at the coming time. Only a person's act writes: a check moves `due:` to the ring after the one it answered, and Put back moves it to the next one. The hour is local time, so nine o'clock stays nine when the clocks change; a time in the hour the clocks skip in spring rings an hour later that day, and one in the hour that comes twice in autumn rings once. A phone is handed the thirty rings after the next one and sets each as the one before goes off (`ReminderPlan.kt`), so the task goes on ringing while the app is closed.

An hour said with no morning or afternoon is read by the part of the day when one is said ("every night at 9" is 9 PM; "every Friday night at 12" is the midnight that ends Friday), and otherwise one to six is the afternoon and seven to eleven the morning. A month that is too short for its day rings on its last day (the 31st is the last day of every month, and the list says "on the last day of every month"), and 29 February rings on the 28th in a year without one. Every other week starts with the first of its days still ahead: "every other Friday", said on a Wednesday, is this Friday and then the one two weeks on. Which weeks is kept in the tag as a week number counted from a fixed Monday (even or odd), not as a date, so every device works out the same weeks from the row; the list and the reply say which day comes next ("every other Friday at 9:00 AM, next on December 11"), and saying the same reminder again keeps its weeks. What is not repeated: every so many days or months ("every three months", "every other day"), a day of the week counted within a month ("the first Monday of every month"), two days of a month at once, by the hour, a week, two weeks, a month or a year with no day named ("every month at 9"), and two times in one day. Such a task goes on the list with all its words and no reminder, and the reply says so ("I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. This one is on the list with no reminder."); it is never turned into a one-time reminder. How often with no clock time ("call mom every Sunday") is a plain task, as a day with no clock time is. Words that only look like how often are left alone: "send the daily report at 5 pm" is once, at five. The repeat is read by the app, not by the model: the model's line keeps the person's words and the app reads them, and where the line leaves the repeat out, or adds a "PM" the person did not say, the message decides. One clause of the kit's instructions was reworded for it ("A task with a time, once or repeating ("every Friday at nine"), is reminded by Zynkbot"), because told only of "a task with a time" a model asked in a looser way answered that repeating reminders cannot be set. It was measured before and after with `labs/reply_bench/cases_todo.json` (57 cases; p01 to p23 were written for this), three runs per case, a case passing when all three runs do: with the app's reading on, the phone's model went from 50 to 56 of 57 and a cloud model from 55 to 57; with three kits on (eleven cases, p21 to p23 among them), from 8 to 9 and from 10 to 11; the model alone, from 36 to 48 of 57 and from 53 to 54. A second run with the new text in place gave 55 and 57 of 57 and 11 and 11 of 11, and no run under either wording wrote a repeat into a task that had not asked for one.

**The Grocery kit** keeps a shopping list. Say "we're out of milk" or "add bananas and dish soap", typed or through "Hey Zynk", and Zynkbot answers "Added milk to your grocery list" and puts the item on the list with its store section and any quantity you gave. "Got the eggs" checks one off; "what's left on the list" reads back what is still needed. **Kits & snap-ins**, then **Grocery**, opens the list window: items still needed grouped by section in store order, a checkbox each; a check in the store moves the item to "In the cart", where unchecking puts it back, and **Done shopping** marks everything in the cart as bought (if the cart still holds things the next day, Zynkbot asks "Did you finish shopping?" and changes nothing until you answer); a line at the top adds an item by hand; "Bought before" below shows what you have bought, when, and a + to put it back. A removal, whether a reply did it or you pressed ✕, keeps the item for a week under "Taken off the list" with a Put back button, and the reply says it in Zynkbot's own words ("Taken off the list: milk. If that's wrong, say "put milk back"."), so a wrong one is caught (2026-11-28). The ✕ on a row there forgets the item for good. A "What is this?" card at the top of the Grocery list and of the Kitchen window says how each works and how the two feed each other. Under the hood each item is a memory in the `grocery` namespace with its state in tags, so it syncs, backs up and appears in the Memory Manager like any other, and the model reports a change with a line it is asked to end its reply with (`[kit:grocery add | milk | dairy | 1 gallon]`), which the app takes off the reply and applies. A turn that changed the list is not also sent through the memory extractor.

**Where a grocery item is filed is the app's decision** (2026-12-07; `kits::filed_section`, the `filing` table in `kits/grocery.json`). The kit's file lists about 430 common things under their sections. An item is filed by that table whenever it knows the name, whichever way the item came: said or typed in the conversation, typed into the list window, checked as out in the Kitchen window, or caught by the app's own "we're out of" check. The longest phrase of the table found in the name decides ("peanut butter" is pantry, not dairy), then the word later in the name ("beef stock" is stock). The model's section is used only for a name the table does not know. Before this, an item typed into the window or added by the app had no section at all and went to "other", and the phone's model wrote "other" for what it could not place: on Matt's list of 7 December eight of sixteen items were there. An item already stored under "other" is shown where the table puts it.

**How many of a grocery item** (2026-12-07; `kits::split_count`, `kit_set_quantity`, `"counts": true` in the kit's file). An item always had an amount (the `qty:` tag), but only the model could set it, from how a thing was said. Now the app reads a number off the name wherever the name comes from: "2 Powerade zero", "two Powerade zero" and "Powerade zero x2" are the item "Powerade zero" with the amount 2; "2 pounds of chicken" is chicken, 2 pounds; "a dozen eggs" is eggs, a dozen. A name that only begins with a number is left alone ("7 up", "2% milk", "5-hour energy"). In the list window each item has a plus, and a minus once there are two or more; one of a thing shows no number. An amount in words ("two pounds") is shown as said and has no plus or minus.

**The Kitchen kit** knows what is in your kitchen: four checklists (cupboard, fridge, freezer, spices) when it goes on, then what you buy on the Grocery list and what you say you are out of. Tap **Kits & snap-ins**, then **Kitchen**: your kitchen opens, one list of everything in it, in columns: check a box when you run out of something and it goes on the Grocery list, uncheck it if you have it after all and it comes off, and the box unchecks by itself when you buy it and tap Done shopping. The ✕ removes an item from the kitchen for good. Something new on the Grocery list shows there too, checked until it is bought (2026-12-06; before that a checked box meant "I have it"). At the foot of the window is the button **What can I make tonight?** (2026-12-20): it sends a request of its own, and the reply proposes three meals from what the kitchen holds and names the one or two things a meal would still need; nothing a model proposes is put on the Grocery list. Give Zynkbot a recipe and ask for it keto or for two. **Meals you made** (2026-12-06): type a dish into the Kitchen after you cook it. From 2026-12-06 to 2026-12-20 the Kitchen then asked "How did it go?" with Good, OK and Not again, kept a note under each dish, and told Zynkbot the last eight dishes with how each went. Since 2026-12-20: after a meal made from a recipe the Kitchen asks "You made chili. Save this to your recipes?" with three answers, Save as it was, Save with a note, and No; a note becomes the recipe's last line ("Note: less paprika."), so it reaches Zynkbot when the dish is named; a dish that was only typed has no recipe and is not asked about; a dish answered No, and a typed one, leaves the section once its leftovers are gone, and a dish with a saved recipe stays. Zynkbot is no longer sent the list of past dishes. The dishes sync, are in the backup, stay out of the Memory Manager, and go with "Forget everything from this kit". **The freezer** (2026-12-08) is the one list whose things carry a count, with − and + beside each: "hamburger (1 lb) ×6", "chili ×3". Until 2026-12-20 sentences changed the counts too ("put six pounds of hamburger in the freezer", "I took a chili out of the freezer", "I froze the rest of the chili"); they are gone, and − and + do it. What stays by sentence: "we're out of chili" clears it on the way to the Grocery list. Under a dish's leftovers, Froze it asks how many portions and moves the dish into the freezer. Zynkbot is told the counts, so a frozen dish can be dinner with no cooking. **Running low** (2026-12-09, KI-165): being on the Grocery list no longer means being out of the kitchen. A needed item is marked as running low (the `low` tag) when the message that added it said there is still some ("running low on", "almost out of", "I have it but add it anyway"), or said nothing either way about a thing the kitchen holds; "we're out of eggs" and "the milk went bad" say it is gone. The Grocery list shows "running low" beside such an item, and the kit names it among what the kitchen holds: "In the kitchen now (bought in the last two weeks): bread, eggs, Peanut butter (running low)." Bought or taken off the list, the mark goes. Not there yet: telling it what you made by voice. (A meal log with macros is the Diet snap-in, not this kit.) The first paid kit, a one-time purchase on containai.ai, free while Zynkbot is in beta (2026-12-03).

**The Scanner kit** (2026-12-06, Matt: the scanner as a kit of its own, bought once, free with Diet) has a window and no part in the conversation: its file has no instructions, so it adds nothing to the prompt. `ScanModal.jsx` scans with the app's own scanner (or takes a typed number on a computer) and calls `scan_lookup`, which answers from a name the person gave that barcode before (`scanner.rs`, memory rows in namespace `scanner` tagged `code:<digits>`, hidden from the memory screens like the food log's rows) and otherwise makes one request to Open Food Facts (`diet_online::scan`). The answer carries the name and brand even when the entry has no usable numbers, so something that is not food can still go on a list. From the card: Grocery list (`kit_add_item`), Food log (`diet_log_product`), or keep a name (`scan_remember`). The kit's switch is the permission for the request; with it off, or its free days over, the command refuses. Open Food Facts covers packaged food from most countries (tried 2026-12-06: products from France, Japan and Britain were found) and little that is not food. Its sister databases for other goods are small: the one household barcode asked of the three of them directly was in none, so they are not asked.

**Paid kits say what they are before they are bought** (2026-12-06). A kit file carries `price`, `bonus` and `includes` (kits that come with it for good: Diet includes Scanner; `kits::set_unlocked` writes the included kit as bought in its own right, and `kits::access` also reads the bringer's flag). On the Kits and Snap-ins pages a paid kit that is off and not bought has no switch: its card opens a description page (what it does, using it, the bonus, the price, the free days, the buy link and code box once the store is live, and the button that turns it on).

**The app's symbols come from Lucide** (2026-12-07; `components/Icon.jsx`; ISC license, credit in the README). The main screen's symbols, the message box's row, the reply buttons, the thread header and history panel, the timer and reminder lines, the kit buttons and the System Controls page headings, are drawn from one icon set at one line weight, in place of the emoji that every platform drew its own way (Matt: "they look like sloppy MS Paint drawings"; chose Lucide after browsing the sets). A kit names its symbol in a `lucide` field; the emoji in `icon` is the fallback. The deeper pages still carry emoji and are changed as they are touched.

**A thread names itself** (2026-12-07; `thread_names.rs`, migration 0030). Until then a thread's title was the first sixty characters of its first message. Now, after the third exchange, the local model (never a cloud one; nothing is sent anywhere, and a device without a local model does nothing) is handed the first six messages and asked for a title of three to six words; every six exchanges after that it is handed the last six messages and the title is rewritten, so it follows the subject. The work runs after the reply, in the background, and the page is told by a `thread-named` event. "Name it" in the conversation header does it on demand. A title the person typed sets `title_by_user` and is never written over. Matt: "for security reasons, naming the thread could always be done by the local model. That way, a user doesn't have to worry about the conversation going out somewhere as a whole to be assessed."

**"Share folder" became "Files from this device"** (2026-12-09; `utils/shareNames.js`, `ZynkLinkPanel.jsx`, `ZynkFileBrowserModal.jsx`). Two testers read "share folder" as one folder that both of them held, and it took a quarter of an hour to straighten out. Each device has its own folder and lets its linked devices look into it, so the pages now name a folder by whose files are in it: this device's is **Files from this device** (on a phone with the note "files you download go here too"), and a linked device's is **Files from** that device's name, for example "Files from Dad's phone". On a computer "Share a Directory" is "Show a folder to your linked devices", with Show and Stop showing. Nothing about where files are kept has changed.

**Several files at once in a file list** (2026-12-07; `ZynkFileBrowserModal.jsx`). Select at the top of the file browser, or a long press on a file on the phone, turns on a checkbox per file. One bar under the list acts on what is checked: Save (on the phone into the Zynkbot folder, with the saved pictures offered to the gallery once, together; on a computer into one folder chosen once), send to the Knowledge Base, or Remove from one's own share. Done leaves the mode.

**The Kits button** (`KitRow.jsx`; 2026-12-07). The kits and snap-ins that are on are behind one button. On the desktop it is a small one, first in the message box's own row before KB, in the same style. On a phone it is a full button, **Kits**, in the grid beside Send (Matt, 2026-12-11: "it's going to be used all the time and it's really small and at the very edge of the screen"); with no kit on it is not drawn and Quick runs across. A tap raises a sheet above the box with one button per kit; a kit with one ready-made message runs it (Grocery opens its list), a kit with several shows them in the sheet with a way back; choosing one closes the sheet, as does a tap anywhere else. The puzzle piece stays as the kit symbol. Until 2026-12-07 this was a row of its own above the message box that folded into a puzzle-piece tab (Matt, 2026-12-06 and 2026-12-07: "it's kind of clutter on the screen", "a bar right across the center of the screen, right above the conversation").

**The Diet snap-in** (first build 2026-12-06) is a food log you keep by talking. Say "I had two eggs and three slices of bacon for breakfast", typed or through "Hey Zynk", and each food goes in the log for that day and meal with its calories, carbohydrate, protein and fat. The numbers are looked up by the app in the USDA food table that ships inside it (FoodData Central SR Legacy, 7,793 foods, public domain); the AI names the foods and the app does the arithmetic, and nothing is looked up online. Zynkbot answers with what it logged and the day so far against your goals, for example "Today so far: 342 of 2,500 kcal, 1.3 of 25 g carbs". You set the goals yourself: a way of eating if you follow one, and daily numbers for calories, carbs, protein and fat. It is switched on from Snap-ins in System Controls. **Kits & snap-ins**, then **Diet**, opens the Food log: the day as bars against your goals, the entries by meal, a box to add one, the last seven days, and the goals. Tap an entry to change the amount, pick a different food from the table, type the numbers from a package, or remove it. A correction is kept: numbers typed for a food, or a row picked by hand, are used the next time that food is logged, by weight when the table knows it and by count otherwise, until "Forget my numbers for this food". The log is corrected by voice too ("I didn't have the hash browns", "actually it was half a cup"). Say the amount when it matters ("a cup of hash browns"); without one, a usual serving is counted. Carbs are counted net of fiber for a keto or low-carb way of eating, or when "Count net carbs" is checked in the goals: the bar, each entry and the reply then give net carbs with the sum shown ("11.2 g carbs less 5.1 g fiber"), and fiber for the day has its own line either way. Food log rows are kept out of the Memory Manager, Recent Memories and recall; they carry no search vector and sit in their own namespace.

More in the Diet snap-in (2026-12-06, after Matt's first walk through it):
- **A product is taken without asking only when its brand was named.** Otherwise the entry carries how many products match (`pick:N`) and says "Several products online match. Tap to choose."; with the lookup off it offers "Look this up online?", which shows what a lookup sends before turning it on.
- **A barcode number typed into the add box** is looked up like a scanned one. The card shows the number read, so a misreading can be seen.
- **The scanner** accepts a number only when two frames running read the same one, and asks the camera for 1280 by 720 frames.
- **Meal and favorites (2026-12-06):** an entry's panel has a Meal choice, so an entry can be moved between breakfast, lunch, dinner and snack. "Add to favorites" on an entry keeps the food, its amount and its numbers in a Favorites list under the entry box; Add logs a copy for the day shown, Forget removes it. A favorite is a row of its own in the diet namespace (tag `fav`), not a log entry, so it outlives the entry it was made from and syncs with the log.
- **My foods:** what is kept for foods (typed numbers, a table row picked by hand, a product picked online), each with Forget. "Forget my numbers for this food" on an entry also puts that entry back to the table.
- **Progress page:** thirty days of calories against the goal, days logged, averages over the logged days. **Weight is optional**: one row a day when the person writes one, a line when there are two or more, nothing in the prompt and nothing that asks.
- **The log as a file:** a CSV of every entry (and the weights) written to the Zynkbot folder on the device. Text that a spreadsheet would run as a formula is made plain. Nothing is sent.
- **Said aloud:** the phone's voice says the app's own summary after a kit's lines ("Logged 2 eggs and 1 cup broccoli, 186 calories. Today so far: ..."); it used to stop at the model's first sentence. Someone else's food said hands-free ("my son ate three hot dogs") is answered "Not logged: the food log counts only what you eat yourself" instead of silence.

Made dishes (2026-12-08, KI-144). The USDA table is of single foods, so about sixty common names for dishes (sandwiches and subs, chili, stew, the usual soups, lasagna, spaghetti and meatballs and more) point at the nearest real row and are marked "check this": the numbers are a typical recipe's. A food that names a dish is that dish or is not found (`diet::lookup`, `DISH`); "turkey sandwich" is no longer four ounces of turkey. A bowl of chili, stew or soup is a cup and a half, and "large" or "small" before a bowl, glass, slice or serving counts. A calorie correction can share a message with a new food ("the chili is about 600 calories and I'm also having a cup of yogurt"): the message is read in its parts (`diet::clauses`, `clause_fix`). Every drop-down in a kit's window (the Kitchen's sections, the Food log's Favorites) is closed each time the window opens.

Packaged foods and brands (2026-12-06). The table inside the app is the USDA's and has no "Hormel chili". With **Look up packaged foods online** checked in the Food log, a food the table has no sure answer for is looked up at Open Food Facts, a free public database kept by a non-profit, when you log it; and an entry's "Look up online" searches by name and brand or by the number under the barcode and lets you pick the product. The box is off until you check it, and with it off the snap-in sends nothing. A lookup sends the food's name or barcode number and, as every internet request does, your internet address: no account, no name, nothing else from the log, and nothing at any other time. A VPN hides the address. The numbers there are typed in by volunteers, so a looked-up entry says what it was looked up as and stays editable: compare it with the label on the package. A product looked up once is kept for that food, so logging it again asks nobody; an amount is counted in the package's servings, or by weight if you give one. On Android, **Scan a barcode** opens the app's own scanner (2026-12-06): the camera's frames are read inside the app by an open-source decoder, never saved and never sent, and only the number read is looked up; the product is shown and added by servings. It uses the camera permission the app already had and no Google service. The data is used under the Open Database License. When the app is not sure which food you meant it says "Check this"; a food the table does not have is logged without numbers until you type them, and numbers you state yourself ("a protein bar, 200 calories") are used as said. "Yesterday I had..." goes on yesterday. It works without the Kitchen kit; with both on, "What can I make tonight?" keeps to what is left of your day. Still to come in this snap-in: barcode scanning and an online lookup for packaged foods.

A dish no table has (2026-12-08, Matt: "let a cloud model estimate a home-cooked dish the table lacks, but make sure that you have a pop-up of the results for approval"). An entry logged with no numbers makes the core send `diet-estimate-wanted`; the page (`DietEstimate.jsx`) asks `diet_estimate`, which puts one question (`diet::estimate_prompt`: the food and the amount, one line of JSON back) to the cloud model chosen for the conversation and reads the answer with `diet::read_estimate`, which refuses numbers that cannot be right. The pop-up shows calories, carbohydrate, fiber, protein, fat and what the model assumed; "Use these numbers" writes them through `diet_update`, so they are the person's own numbers from then on and are kept for that food; "No thanks" writes nothing. With a local model chosen nothing is asked by itself (`estimate_backend` tests for a local model first); the button "Ask a cloud model for an estimate" on an entry with no numbers, or one the table guessed at, is the person's own ask and goes to the first provider that has a key. Tried on eight lines against two providers: seven dishes read, "a wrench" answered as unknown by both.

What the table is not sure of (2026-12-09, KI-156, Matt: "First the table and then a call for anything that it doesn't immediately have information for"). The table takes a common name it finds inside a longer dish for the dish, which made a restaurant's fish and chips an ounce of potato chips. So an entry that comes back as a guess, or with no numbers, is put to the cloud model being talked to before the reply is composed (`commands::kits::estimate_unsure`, from the conversation in `chat.rs` and from the Food log's box in `diet_log`): the same one question, all entries at once, 20 seconds at most. A good answer is written by `diet::apply_estimate` as the entry's numbers, stored the way typed numbers are (source "stated", so they follow a new amount) and named "estimate by Claude: what it assumed", which the reply, the spoken reply, the Food log and the exported file all show. It is not kept for the food: nobody has looked at it. When somebody has, they can keep it (2026-12-09, Matt: "if the user goes in and looks at it, they should be able to save it if it's correct"): the opened entry says the estimate is for this entry only, and **Save**, pressed with the numbers left as they stand, stores them as the person's own for that food, the same as typing them, so they are used each time it is logged (until 2026-12-18 three words in that sentence, **Keep these numbers**, were the only way, Save did nothing, and Matt pressed Save). Nothing is asked with a local model chosen (tested first, since a model file's path can hold a provider's name). There a guess is kept only when the table's row stands for the whole of what was said (2026-12-09, Matt: "go ahead and build the fix so the phone's own model logs empty numbers"). The lookup records how it came by a row (`diet::How`); a common name that is only part of the dish, or the row merely sharing the most words, is taken off (`diet::clear_guess`), so the entry is logged with no numbers, the reply says "Logged 1 Applebee's fish and chips with no numbers. Tap it in the food log to fill them in.", and the Food log says above the list that the day's totals leave it out. On 55 restaurant dishes with published calories those rows were within 20% on 3 of 40 and too low on 36 (`docs/BENCHMARKS.md` 5c). A made dish the table has by its name ("a bowl of chili") keeps its typical numbers, marked "Check this". The person's own numbers for a food are never taken off and never put to a model (`diet::own_numbers`). A food with packaged products found online is estimated as well (KI-162, Matt: "get the cloud estimate even when a packaged product shares its name"): the entry keeps the count of products and says one also matches, and tapping it opens the lookup so a label's numbers can replace the estimate. The pop-up above remains for an entry still without numbers and for the button.

The core app stays free and complete, Grocery kit included. Kitchen and later kits are one-time purchases; the only thing a kit ever sends to ContainAI is the purchase code, once, when it is entered.

---

### 📂 Namespace Categories

Every memory is assigned a **namespace** — a category label auto-detected from the memory's
content, used to organize and filter memories in the Memory Manager.

**Canonical namespaces:**
`personal`, `work`, `career`, `health`, `family`, `education`, `technology`, `science`,
`philosophy`, `politics`, `travel`, `achievements`, `biography`, `kitchen`, `hobbies`

**UI features:**
- Namespace filter dropdown in Memory Manager
- Namespace selector when editing memories

**Note:** Namespaces are category labels, not folder hierarchies. You cannot create custom
namespace trees in the current UI — memories are categorized into the canonical list above.

**Planned:** Custom namespaces (user-defined categories) and custom modes (user-defined containment modes) are on the development roadmap.

---

### 🔒 Containment Modes

Multiple safety modes with category-based filtering.

| Mode | Safety Level | Use Case | Blocked Categories |
|------|-------------|----------|-------------------|
| **Guardian** | Moderate | General use, blocks severe harm | Violence, sexual, self-harm, weapons |
| **Child** | Strict | For minors, blocks all unsafe content | All unsafe categories |
| **Sovereign** | Warnings only (default since beta 3) | Warns but doesn't block | None (warnings only) |
| **Witness** | No filtering | Full freedom, no restrictions | None |
| **HIPAA** | Healthcare-oriented | Stops a message with an identifier in it, removes identifiers from recalled text, refuses medical advice requests | A message holding an identifier; diagnosis, dosing and treatment requests |

**Safety Implementation:**

**Desktop/Laptop:**
- Uses **toxic-bert** (a 12-layer BERT, ~500MB) for local, offline content filtering
- Detects: violent crimes, self-harm, sexual content, child exploitation, dangerous advice, hate speech
- Runs locally, fast enough to not be perceptible to users in normal conversation
- 100% private - no data leaves your device

**Child Mode:**
- Uses **OpenAI Moderation API** for strict filtering.  Currently available models that run locally can be tricked by a clever child, so an API call to OpenAI is used because child safety is at issue.  If local distributed AI inferences are possible local models may become sufficient.  Currently - requires OpenAI API key.

**HIPAA Mode:**
- **Ten kinds of identifier checked**: record or member number, card number, SSN, phone, email, labeled birth date, street address, ZIP, IP address, a name introduced as a patient's
- **A typed message with one is not sent**: the reply says what was found, and nothing is logged, stored or sent. In recalled memories and Knowledge Base text the identifiers are removed before the model call, and the reply says what was removed
- **Pattern matching, not understanding**: a name with nothing to mark it is not removed (see the HIPAA guide's Known limits)
- **Audit logging**: Daily JSON logs in `logs/hipaa_audit/` in the app data folder
- **Memory extraction disabled**: Personal memory system fully disabled in HIPAA mode — extraction pipeline does not run
- **Medical disclaimers**: Auto-appended to health-related responses

**HIPAA is one example.** The containment architecture is designed to be extended to other regulated industries — legal (attorney-client privilege), financial services, mental health records, and others. HIPAA is the first fully-specified implementation. See the [HIPAA Security Integration Guide](HIPAA_SECURITY_INTEGRATION_GUIDE.md) for deployment detail, use case scenarios, and compliance context.

---

### 🖥️ LLM Backend Configuration

Zynkbot supports multiple LLM backends with mid-conversation switching via the UI.

The keys are on the Current Model page (the gear, Current Model, then **Keys and servers**): one fold per provider, closed until you tap it; the header already says "Configured" or "Not set", so you can check every key without opening anything. The Web search fold (Brave key, SearXNG address) is only needed for searches made with a local model.

<img src="../../assets/settings.png" alt="Settings and API configuration">

#### Option 1: Local Inference (Default, Privacy-First)

**How it works:**
- Desktop: place `.gguf` model files in the models folder (`Add Models` on the Current Model page opens it)
- Phone: put the `.gguf` in the Zynkbot folder (Files app or Share sheet), open the ZynkLink file list and tap **→ Models**; the file stays in the folder so it can be passed on
- From a linked device over Wi-Fi: browse its share in ZynkLink and tap **→ Models** on the `.gguf`; no internet involved
- The Current Model page lists the model files on this device with their sizes, with **Move to…** and **Remove** for each (added 2026-10-23)
- Models are auto-discovered and appear in the model picker
- No API key needed - runs completely offline
- A fresh install offers the Zynkbot model at the end of setup, on every platform (2.4 GB download from Hugging Face, checksum verified, resumable); "Later" leaves a Download button on the Current Model page

**Recommended models:**
- **Zynkbot model: Sophro-4B-memory-v1, Q4_0** (2.4GB) - Qwen3-4B-Instruct-2507 fine-tuned on memory extraction; phone-sized and fast; the Q4_0 file (a Q4_K_M of the same model from elsewhere scored lower and read prompts 40% slower on a Pixel)
- **Gemma 4 12B** (7.1GB) - the clear pick for a computer with the RAM; closest to the cloud models on the benches
- **Gemma 4 E4B** (5.0GB), **Qwen3.5 9B** (5.7GB) and **Ministral 3 8B** (5.2GB) - alternatives offered by the wizard and the installers, each with its measured strengths and weaknesses stated (BENCHMARKS.md section 5)

**Download:**
- The setup wizard offers the Zynkbot model at first run; `install.sh` and `install.bat` offer it and the three larger models during a source install
- Or download manually from [Hugging Face](https://huggingface.co/models?library=gguf)

**Performance:**
- CPU: Works, but slower (15-90s responses)
- GPU (CUDA): 2-30s responses (hardware dependent) 
- Quantized models (Q4_K_M) recommended for best speed/quality balance

#### Option 2: OpenAI API

**Configure in Settings:**
- Open the gear, Current Model, and scroll to **Keys and servers**
- Add your OpenAI API key: `sk-...`

**Features:**
- High-quality reasoning
- Wide model availability

#### Option 3: Anthropic API (Claude)

**Configure in Settings:**
- Open the gear, Current Model, and scroll to **Keys and servers**
- Add Anthropic API key: `sk-ant-...`

**Features:**
- Excellent reasoning and code generation
- Large context windows

#### Option 4: xAI API (Grok)

**Configure in Settings:**
- Open the gear, Current Model, and scroll to **Keys and servers**
- Add xAI API key

**Model Switching:**
- Switch between any configured backend via dropdown in chat UI
- Switch mid-conversation without losing context
- Memories persist across all backends
- API backends send prompts to third parties (memory stays local)

**Note on API providers:** The four cloud API providers (OpenAI, Anthropic, xAI/Grok, Mistral) are currently hard-coded. **DeepSeek's cloud service was offered from 7 to 9 December 2026 and has been removed.** It was up and running and it worked: it spoke the OpenAI format at its own address, and on 29 test questions it gave the same answers as Claude and OpenAI on general questions and refused on China's own topics. It was taken out on 9 December 2026 because of its data policy. As we read DeepSeek's privacy policy that day, what is sent to the service is stored on servers in China and kept for as long as the company finds necessary, and we found no setting that keeps what is sent out of training or shortens that time. A question to a cloud model carries the memories recalled for it, the recent turns of the conversation and the lists of any kit that is on, and no warning in the app could make that an informed choice each time. It was never in a public beta. A device that had it chosen is told so and offered the other models, and its saved key is deleted from the device. Models from China that run on the device are a different matter and stay: nothing leaves the device, and the Zynkbot model itself is built on one. If you see this differently, you are welcome to open a discussion on GitHub. Adding additional providers (Gemini, etc.) is straightforward — each requires a small adapter implementing the shared LLM trait.


#### What the cloud models cost you (2026-12-09)

Under the gear, Current Model, **Keys and servers**, the link **What will this cost?** opens a page that begins with **What you have used**: today and this month so far in dollars (and last month, once the device was counting then), then this month by model, with the number of calls, the tokens sent (and how many of those were read at the provider's cache price), and the tokens that came back. Every call to Claude, GPT, Grok or Mistral is counted from the figures the provider reports with it: replies, the memory work behind them, the searches a provider runs for you, second opinions in Ensemble mode.

- The dollar figures are worked out from list prices read from each provider's own price page, and the page says on which day. For Grok the figure is xAI's own, sent with every call. A model with no price on file is shown in tokens only, and a total that includes one reads "at least".
- Each device counts the calls it made itself, from the day this build was installed. Counts per day, provider and model are all that is kept: nothing of what was asked or answered.
- Not counted: dictation sent to OpenAI, which is billed by the minute, and a reply stopped before its counts arrived.
- The bill itself is on the provider's own page, and the section links to it.

#### How much of a conversation a cloud model reads (2026-12-09, KI-170)

A cloud model is handed the whole conversation up to about 80,000 characters (roughly 20,000 tokens); until then it was the last 40 messages. Past that size the oldest messages are left out in steps of 20, and the model is told that the beginning is not shown to it and what to answer when asked for something from that part: that it is further back than it can see, and that the search in Conversation History finds it. Since 2026-12-18 the person's first message of the thread, up to a thousand characters, goes along ahead of the later part with a line marking the gap, so "what did I first ask you here" has its answer. The unchanged beginning of a long conversation is billed at the provider's cache price while questions follow each other within about five minutes: Claude is told where to keep it, GPT and Grok keep it by themselves. The model on the device reads the last eight messages, as before.

A cloud model is also told what memory keeps: short facts from your own messages, never a recipe, a list or a letter it wrote. Asked to save such a text, it says that it is not saved and that the conversation stays in History, unless a kit saved it (the Kitchen's recipes).

---

### 💬 Conversation History

Every completed exchange is automatically saved to a local database. Conversation history is the raw message log — distinct from the memory system (which stores extracted facts).

**Features:**
- Sessions grouped by date (Today / Yesterday / This Week / Month)
- **Find a word, in any conversation or the one you are in** (2026-12-09; Matt, far down a long thread and looking for a recipe given at its start: "I'd like to be able to search for chicken"). The search box at the top of the panel looks in the titles and in every message of every conversation, the one on screen included. Results come as one flat list: the conversation on screen first, under **Current thread**, when the text is in it; then threads whose title contains the text; then the rest by date. Under each result is a line of the newest message that contains the text, and beside its message count stands "found in 7", the number of its messages that contain it. The text is taken as typed and as one phrase, and capitals do not matter.
- **A result opens at the match.** The thread opens at its newest message that contains the text, not at its end. The text is marked in every message that holds it, and a bar at the foot shows the place among them, "1 of 7", with an up arrow to the older matches, a down arrow to the newer ones, and an X that clears the marking and leaves the thread where it is. A thread found by its title alone, or opened with nothing in the search box, opens at its last message as before. On a computer **Ctrl+F** opens the panel with the cursor in the search box (`utils/findInThread.js`, `ConversationHistoryPanel.jsx`, `conversation_history::search`).
- Date range filter to narrow results
- View complete message history for any session; a thread opens at its last message
- **Resume** — reload a past session into the active chat, restoring full conversation context
- Delete individual sessions
- **Clear All** deletes every conversation after a confirmation; it sits at the foot of the list, out of the way, and the X in the upper right corner closes the window (Matt, 2026-12-08)
- **Export a sealed copy** (2026-12-09; `SealedCopy.jsx`, `seal.rs`), at the foot of an opened conversation: a file with the text of that conversation and a seal made with a key kept on the device. The seal shows that nothing in the file has changed since it was sealed, and which device sealed it. It does not show when it was sealed beyond the device's own clock, and it says nothing about the conversation before that moment. A computer writes the file to `Documents/Zynkbot/seals`; a phone hands it to the share sheet and keeps no copy, because the phone's Zynkbot folder is one its linked devices can see. A sealed copy exists only because the person made one, and Zynkbot sends it nowhere. **Check a sealed copy**, under the same button, opens a file and says whether it is unchanged and whether this device sealed it; any copy of Zynkbot can check a seal
- **Pin** a conversation (pin icon on its row) and it sits in a "Pinned" group at the top of the list whatever its date; every thread is listed once, so a pinned thread is not under its date as well, and the thread in use is only under "Current thread" until you leave it; pinned state is included in cloud backups <!-- added by Claude 2026-09-09, review -->
- **The groups are drop-downs** (Matt, 2026-11-18): each group bar shows its name and how many threads it holds, and a tap opens or closes it. Current thread, Pinned, Today, Yesterday and This Week open by default; the months are closed until opened. A search shows one flat list, with nothing to close.
- **The app opens to the thread you were in last, on any device, unless you closed it with New** (tester Mike, 2026-11-17). Opening Zynkbot on any of your devices puts the thread last written to on screen, so you carry on where you left off. New closes that thread: the mark travels with sync, and a closed thread is not opened again on any device, nor is an older one shown in its place; the app opens empty until a message is sent somewhere. A device that still has the closed thread on its screen clears to an empty conversation when the mark reaches it and nobody is using it (nothing typed, no reply under way, no voice in use), and says "This conversation was closed on another device. It is in History." (2026-12-09, KI-137: until then such a device kept showing it, which is what Mike saw on three devices). A closed thread opened from History to read is left alone. Sending a message in a closed thread reopens it. History still lists closed threads. From 11-12 to 11-17 the app opened empty and offered the thread on a "▶ Continue: <title>" line, which Mike's first message had seemed to ask for; his second said that a thread he had not closed should simply be there, and one he had closed with New should not come back on three devices. Hands-free "Hey Zynk" turns join the current thread from outside the page, so an open thread on screen is where they appear. <!-- added by Claude 2026-09-09, review -->

**HIPAA mode:** Conversation history is completely disabled. No records are written — raw conversation text is more sensitive than extracted facts, and disabling both is the correct default.

**Access:** Click the **History** button in the Conversation pane header (top of the chat area)

> **MemoryVault (v2.0+):** The conversation history tables include hash chain columns (`entry_hash`, `prev_hash`) reserved for MemoryVault — a tamper-evident layer that cryptographically verifies no records have been altered. Basic conversation history is v1.0; hash-chain integrity verification is v2.0.

---

### 🎭 Conversation modes

A conversation mode is a short set of instructions put in front of the prompt for the conversation you are in. It changes how the model answers, not what it can see. The **Mode** control sits to the right of the conversation title; it opens a list with one line on each mode. While a mode other than Normal is on, a line under the title says what it does. The mode applies until you set it back to Normal or reload the app.

| Mode | What it does | Learns about you |
|---|---|---|
| Normal | The usual Zynkbot: warm, direct and honest. Nothing extra is sent. | Yes |
| Tool | Does what is asked and nothing more. No commentary, no suggestions. | No |
| Debate | Challenges weak reasoning and names the weakest point; argues the other side when asked. | Yes |
| Premise | Takes what you state as true for this conversation and reasons from it, no fact-checking. | No |
| Editing | Fixes grammar, spelling and clarity only; keeps your wording, tone and meaning. | No |

Since 2026-11-17 (Matt, after a tester's Editing-mode paste produced two memories about a family member) Tool, Premise and Editing conversations store nothing about you: a pasted paragraph is someone's words to be fixed, a task says little about you, and a premise is true only for the sake of the argument. "Remember: ..." still stores in every mode. Editing also recalls no memories and sends none of the usual companion prompt: the model gets the editing instruction, the text you returned last (so "shorter" works) and the new text, and nothing else, which is also what makes it fast (`chat_modes::editing_prompt`).

Conversation modes are not containment modes (the safety layer above). A mode is prompt text, plus the memory rule above; containment is enforced in code.

---

### 💾 Save a reply as a document (2026-12-06)

Any reply can be kept as a file. Three ways:

1. **Save**, beside Copy under the reply.
2. Say or type **"save that as a document"**, or "save that as a document called Outreach plan". The app does this itself; no model is asked.
3. Ask for the writing and the saving in one sentence: "organize those results into a list and save it as a document called Outreach plan", or "make a document called Outreach plan with a list of those sites". The model writes the list; the app keeps it and says where.

The file is Markdown (`Outreach plan.md`), named from what you called it, else from the reply's first heading or first words. It goes in the Zynkbot folder: in Documents on a computer, and on a phone the location the Files app shows as "Zynkbot". A second document with the same name becomes "Outreach plan 2". Nothing is sent anywhere. To have Zynkbot answer from the document later, add it in the Knowledge Base. Not yet: changing a saved document by talking ("add this to my outreach plan"); that is on the roadmap.

### 📚 Knowledge Base

**The button: 📖 KB.** An open book with the letters KB, under the message box. The letters came back on 2026-12-08 (Matt: a book alone, which said "Locked" on the second tap, told a new person nothing). The Knowledge Base page (`KnowledgeBasePanel.jsx`) opens with a picture of the button and what one, two and three taps do.

<img src="../../assets/Kbase.png" alt="Knowledge Base interface">

Upload documents and search them semantically during conversations.

Adding a document only puts the file in Zynkbot's folder. Before Zynkbot can talk about what is in it, it must **index** it: read the file and build a searchable index of its contents in Zynkbot's own local database. Until a file is indexed, Zynkbot cannot see what it says. Indexing runs on your device and sends nothing anywhere.

**Supported formats:**
- Text files (.txt, .md)
- JSON files (.json)
- Code files (any language)
- PDF documents
- HTML pages saved from a browser
- Word documents (.docx and .doc)

**How it works:**
1. Index files on the Knowledge Base page (System Controls → Knowledge Base); the page has Sort (Name, Size, Newest) and a Find box above both lists
2. Documents chunked and embedded as vectors using hybrid search (semantic + keyword)
3. Click the 📖 **KB button** (an open book and the letters KB, under the message box) to search your documents for one message (it turns green, **KB on**); click again to lock it on across all messages (orange, **KB Locked**); click once more to turn off
4. Relevant chunks retrieved and included in conversation context

**Features:**
- ✅ Semantic search (not just keyword matching)
- ✅ Context-aware retrieval
- ✅ Upload multiple documents
- ✅ Manage documents via UI
- ✅ On Android, tap **Add files** in the Knowledge Base panel to import documents from the phone's file picker, then index them

**Fabrication guard (KB button on).** The search results decide what the model is told, in one of three ways. (1) At least one chunk scores above the 15% similarity threshold: the model is told to answer from those passages, to quote the row or line it relied on, and to say plainly that your knowledge base has no record of it if the passages do not contain the answer. (2) Chunks came back but none above the threshold: the five best are shown, labeled as weak matches, and the model is told not to answer from general knowledge as if it came from your documents. (3) The search returned nothing: the model is told to say so and to label anything it adds from general knowledge. In cases 2 and 3 a note appears in the reply header ("Knowledge base searched — no strong match; answer may not come from your documents", or "Knowledge base searched — no matching documents") and no memory is extracted from that reply, so an invented answer cannot become a stored fact. A "Remember:" command still stores. <!-- added by Claude 2026-09-09, review -->

**Use cases:**
- Personal documentation (recipes, notes, procedures)
- Work documentation (company policies, technical specs)
- Research papers and articles
- Code repositories

---

### 🔎 Web Search

When a question needs current information, the model says so and a card offers the search with a query you can edit; nothing is searched until you tap it. Hands-free, the search runs without asking. Where the search goes depends on the model you are using (since 2026-10-27):

- **Claude, OpenAI, Grok or Mistral**: the search runs through that provider's own web search tool, on your key, and the reply is that model's answer with the pages it used listed under "View sources". The provider bills it per search (Anthropic: $10 per 1,000 searches, plus the tokens of the search content; the others on their own price lists).
- **A local model, or a cloud model without its key**: results come from the first of these that is set up in Keys and servers: a Brave Search API key; the address of a SearXNG search server (your own, or one you trust); or, with neither, DuckDuckGo. DuckDuckGo blocks a burst of searches from one network for a few minutes, and Zynkbot says so instead of answering "no results".
- **When DuckDuckGo blocks** (2026-12-07; `web_search::cloud_fallback`): DuckDuckGo answers a burst of searches from one address with a human check, and a carrier's shared address can stay blocked for hours. A failed DuckDuckGo search is run once through the first cloud provider the person has a key for (Claude, then OpenAI, Grok, Mistral), and the answer begins "DuckDuckGo blocked this search, so it went through Claude on your key." With no key the failure is reported as before. Matt's word, 2026-12-07.

The query leaves your device in every case; nothing else does. The pages fetched for a local-model search are read on your device.

**Reading a page you point at.** A web address in your message ("what does containai.ai say about pricing?") makes Zynkbot fetch that page on your device, pull out its readable text, and answer from it, with the page listed under "View sources". No search is involved. Up to two addresses per message; a page built entirely in the browser may show little text, and a site that refuses automated visits is reported as such rather than guessed at. Works with every backend, local models included.

### 🎛️ Memory Manager

<img src="../../assets/MemManager.png" alt="Memory Manager interface" width="800">

Professional database-style interface for managing your memories.

**Features:**
- **Search/Filter**: Find memories by content or namespace; the search box also matches tag text (with or without a leading `#`). There is no separate tag filter control, but tapping a tag in About me fills the search for you
- **Inline Editing**: Edit memories directly in the UI
- **Bulk Operations**: Delete multiple memories at once
- **Database-style UI**: No SQL knowledge required
- **Grouped by message** (2026-10-26): the facts taken from one message sit under "What you said" with the day above; tap the quote to read the whole message, editable from any of its facts
- **EXPIRED and Keep**: a passing fact (a parking level, an errand) leaves recall two weeks after its day and stays listed as EXPIRED with a Keep button; a replaced memory is tagged REPLACED with "Undo replacement"; a plan you confirmed as done (see Check-in questions) is tagged DONE and its detail view has "Not done after all", which brings it back into recall

**Access:**
- Click 🧠 **Memory Manager** button in header
- Opens dedicated memory management interface

**Operations:**
- View all memories in database-style table
- Filter by namespace (personal, work, family, etc.)
- Edit memory content and metadata
- Delete unwanted memories
- See a memory's relationships (updates, contradicts, related, same message) in words on its panel, or as a picture in the graph window — see [Memory Relationships](MEMORY_RELATIONSHIP_GRAPH.md) for what they are, what they are for, and their research potential

---

### ✅ Check-in questions (experimental, beta 5)

When something you said you would do (an errand, a purchase, a chore) is about to leave memory after its two weeks, Zynkbot asks once whether it happened, quoting your own words: "A while back you said "I need to get a water filter". Did that happen?" The question appears above the conversation at the start of a session, at most once a day, and only when nothing is typed and no other card is open. Three answers: **Done** keeps the memory as history (tagged DONE in Memory Manager, out of recall), **Not yet** keeps it for two more weeks, **Never mind** deletes it; ✕ leaves it alone. Long-term plans are never asked about, only facts Zynkbot already treats as passing. Not asked in Child or HIPAA mode. The mark that a memory has been asked about syncs with the memory, so the question is asked on one device, not each. Switch it off, or ask the next question now, under System Controls → Experimental → "Ask about old plans".

---

### 🪞 About me (memory report)

Tap **About me** in Memory Manager for a report of what Zynkbot knows about you. It is read straight from the local database with no model call, and nothing leaves the device. <!-- added by Claude 2026-09-09, review -->

**Sections:** the numbers (memories, links between them, named things, conversations, messages, date range, how many memories carry an event date and how many have tags); a **timeline** ordered by when things happened, grouped by month; **categories**; **tags** (tap one to see those memories in the list); **people, places, organizations and things**; **kitchen** (when the Kitchen kit has stored anything); **heard hands-free** (memories stored from "Hey Zynk" turns, so a line the TV said can be found and deleted); **tone**; and the **most recent** memories. Every line that names a memory opens it in Memory Manager for editing or deleting. **Copy as text** puts the whole report on the clipboard. <!-- added by Claude 2026-09-09, review -->

---

### 🗓️ What the extraction call records about each memory

The call that lists the facts in a message (call 2 of the memory pipeline, since 2026-10-24; before that, the single decision call) also returns, with no extra request: the **event date** (when the thing happened, only if the message states or implies it; the value is kept only if it parses, is not before 1900, is not in the future (a future date is never a day something happened; KI-066), and is not a January 1 placeholder), a **category** from the fixed namespace list above, up to five lowercase **tags**, the user's **tone** (positive, neutral, negative, frustrated, anxious or excited, stored as a sentiment label and score) and the **named entities** mentioned, each as a person, place, organization or thing. Values the model omits or gets wrong fall back to the local NLP guess. Memories from hands-free turns are marked with source type `hands_free`. <!-- added by Claude 2026-09-09, review -->

**Older memories** stored before these fields existed were filled in by a background pass after launch until 2026-12-23, when the pass was removed (Matt: go ahead): every memory written since 2026-10-24 has the fields from the start. A memory from before that day which the pass never reached keeps what it had. <!-- changed by Claude 2026-12-23 -->

---

### 🧩 Foundational Memories (System Knowledge)

Foundational memories are system-level entries stored with `user_id='system'` and `namespace='_zynkbot'`. They contain Zynkbot's built-in self-knowledge — what it is, how it works, its design principles, and any domain-specific knowledge configured for your deployment.

**How they work:**
- Automatically excluded from the Memory Manager UI (to keep your personal memories view clean)
- Automatically included in semantic search during conversations alongside your personal memories when your question is about Zynkbot itself (the word Zynkbot or a feature name; see Memory Types above)
- Stored in the same local database as your memories, filtered out of the user-facing view

**Viewing system memories (direct database access):**

```bash
# Linux
sqlite3 ~/.local/share/zynkbot/zynkbot.db

# Windows — open a terminal and run:
# sqlite3 %LOCALAPPDATA%\zynkbot\zynkbot.db
```

```sql
-- View all system memories
SELECT id, title, SUBSTR(content, 1, 100) as preview, created_at
FROM memories
WHERE user_id = 'system' AND namespace = '_zynkbot'
ORDER BY created_at DESC;
```

**Editing system memories:**

```sql
-- Update a system memory's content
UPDATE memories
SET content = 'Updated content here'
WHERE id = '<memory_id>' AND user_id = 'system';

-- Delete a specific system memory
DELETE FROM memories
WHERE id = '<memory_id>' AND user_id = 'system';
```

**Backing up system memories before bulk changes:**

```bash
# Simplest: close Zynkbot, then copy the database with its two companion files
# (zynkbot.db-wal holds the newest rows until they are written into zynkbot.db)
mkdir -p ~/zynkbot_backup_$(date +%Y%m%d)
cp ~/.local/share/zynkbot/zynkbot.db* ~/zynkbot_backup_$(date +%Y%m%d)/

# Or export just the memories table
sqlite3 ~/.local/share/zynkbot/zynkbot.db ".dump memories" > memories_backup.sql
```

**Adding domain-specific system memories (specialized deployments):**

For medical clinics, legal offices, schools, or other specialized use cases, you can add custom system memories that will be retrieved during relevant conversations:

```sql
INSERT INTO memories (user_id, title, content, namespace, source_type, session_id)
VALUES ('system', 'Custom Domain Knowledge', 'Your content here...', '_zynkbot', 'manual', 'seed');
```

Note: this inserts the text only. A row added this way has no embedding and no named things, and a restart does not make them, so recall does not find it. And when an update adds to the built-in texts, every `_zynkbot` row is deleted and seeded again (`seed_system_memories` in `commands/onboarding.rs`), a row added by hand included. Texts that are found and that last need a change to that function.

**Use cases:**
- Customize Zynkbot's self-description for your specific deployment (e.g., an org-specific install - rebranding is allowed as long as a licenses are purchased for commercial uses,"Your Ethical AI" instead of "Zynkbot")
- Add domain knowledge (medical protocols, legal guidelines, educational materials) that surfaces during conversations
- Update or remove entries as your use case evolves

**Best practices:**
- Keep entries concise (1–3 paragraphs each)
- Use clear, searchable titles
- Do not store API keys or credentials — use `.env` for secrets
- Back up before bulk deletions

---

### 🔗 Networking Features

<img src="../../assets/link_and_sync.png" alt="ZynkLink and ZynkSync interface" width="800">

See [NETWORKING_FEATURES.md](../NETWORKING_FEATURES.md) for detailed documentation:

- **ZynkSync** - Memory synchronization across your devices
- **ZynkLink** - File sharing between paired devices
- **ZChat** - Device-to-device messaging
- **Cloud backup** - Encrypted backup and restore of memories, conversation history and API keys (with model choices and web-search settings) to your own storage bucket, with a once-a-week reminder when memories have changed since the last backup (see the Cloud Backup section there)
- **Zynk Backup (not open yet)** - A backup that ContainAI keeps for you, locked on your device before it leaves, so there is no storage to set up. In this build its box in Memory Manager → Storage is grayed, with the line "Not open yet." "Beta testers: try Zynk Backup now" under it is for beta testers: they sign in with a code sent to their email address, and the account is free. Nothing is sent to the service unless you sign in, or press Send to ContainAI in Report a problem.

---

### 🗣️ Hey Zynk: a wake word that learns your voice (Android)

"Hey Zynk" asks a question hands-free, one question per wake. What gets an answer: a question or a request, and since 2026-12-09 words that follow on from the last reply, such as a correction, a clarification, a comment on it or an answer to what was asked; other statements, broadcast lines and words said to another person do not (`voice_prefs::HANDS_FREE_NOTE`, the note sent to the model with every spoken message; KI-164, measured in `docs/BENCHMARKS.md` 5d). With the phone's own model the app makes that decision itself, and it is narrower (2026-12-09, KI-166, Matt's decision): a question, a request, or a sentence that a kit which is on acts on ("we're out of milk", "I had two eggs for breakfast") is answered, and a remark that follows on from a reply is not, because the model on the phone cannot make the judgment and the shape of a remark cannot be told from a line of television (`voice_prefs::device_answers`, `kits::heard_statement`). To talk something over with that model, open the app and use the microphone button; the Voice page says so while the phone's own model is chosen. Two checks run on the phone, with no audio leaving it: a wake-word model decides whether the words were said, and a personal voice profile decides whether it was you, so a television or another person does not set it off. The profile is taught on the Voice page: say "Hey Zynk" twenty times, a score shows from the tenth, and if the twenty are not enough it keeps them and asks for ten more. Each phone is taught once, through its own microphone. The profile keeps learning afterwards from the wakes it answers and from Yes and No on "Was that you?": a newer profile that tests well takes the older one's place, and what the phone files as "not you" by itself gets a second look before it teaches anything, so a profile that is wrong about its owner cannot grow surer of it (2026-12-09, KI-158).

It gets better with use, and mostly through one button (2026-12-06). When the phone hears the words but does not take the voice for yours, and the screen is on, a **"Was that you?"** card appears in the middle of the screen for ten seconds, silently, with a green Yes and a red No. Yes starts listening at once and keeps that recording as yours, so the profile learns the very try it missed; No dismisses the card and keeps the sound as an example of what is not you. The profile is rebuilt after every five new recordings. Everyday use adds only wakes the profile already recognized with confidence, so the taps are what widen it, and as it widens the card appears less and less: often in the first days on a new phone, seldom once the phone knows you. A profile built from fewer than forty recordings never files a rejected wake as "not you" by its score alone. The card shows only when the phone is in doubt: a profile of forty or more recordings asks only about a rejected sound that scored 0.20 or more of the 0.50 it accepts, and a newer one, whose low scores cannot be trusted yet, asks about any rejection but not again within ten minutes of a No or an unanswered card. The full account is in the [Android guide](../ANDROID_USER_GUIDE.md), sections 3 and 5.

### ⏱️ Timer, alarm and stopwatch

Zynkbot's own, on Android since 2026-10-25: "set a timer for ten minutes", "set an alarm for 7 30 AM", "start stopwatch", typed or hands-free after "Hey Zynk". A timer rings with the screen off or the app closed, says what it is, and rings for 30 seconds unless stopped (tap the Stop button, or Stop on the notification; "Hey Zynk" cannot be heard over the ring). Several at once; each shows as a chip above the message box and a notification, both with Cancel. "Check timer", "cancel timer" (or "cancel the ten minute timer"), "check alarms", "cancel the 7 30 alarm", "stop stopwatch", "reset stopwatch", "check stopwatch". Needs Android's "Alarms & reminders" switch for Zynkbot, offered on the Voice page; without it the phone's clock app takes the command. On the desktop, timers run inside the app and ring only while it is open; alarms are phone-only. Details: `docs/ANDROID_USER_GUIDE.md` section 4, `docs/architecture_and_development/ANDROID_ARCHITECTURE.md` section 6a.

### 🕒 The time and the date, answered by the app

"What time is it?", "What's the date?", "What day is it?" and "What's the date and time?" are answered from the device's own clock with no model call (2026-12-09, KI-160; Matt: "go ahead and implement the clock so that it answers instantly, time and date"; `clock.rs`, called in `generate_reply` ahead of any model). On every device, typed or spoken: "It's 3:40 PM." and "Today is Wednesday, December 9, 2026."; a reply that will be read aloud is written the way it is said, "It's three forty PM." and "Today is Wednesday, December ninth, twenty twenty-six." Only the plain whole-message question is taken, with the usual words around it ("hey Zynk, can you tell me what time it is, please"). Anything with a place, an event or another clause ("what time is it in Tokyo", "what time is the game", "what day is Christmas") goes to the model as before, and so does a message with a picture. The exchange is kept in the thread like any other, with "clock" as what answered. Why: three spoken answers in a row gave the minute before, and a wrong time read aloud with no screen to look at is caught late or not at all.

### 🎤 Dictation

The mic button turns speech into text in the message box. Tap it again to stop, or let it stop by itself: since 2026-11-15 a recording ends by itself a while after the last new word (60 seconds since 2026-12-07; it was 20, and 30 with nothing said at all, which cut off a pause to think), and after 3 minutes at most, and the words so far go into the box either way, so a mic left on while you walk away no longer runs until you come back. Two engines, chosen on the Voice page under System Controls:

- **Offline — Vosk** (default): runs on the device, no internet, no audio leaves it. Lowercase text, no punctuation.
- **OpenAI**: the recording goes to OpenAI (model `gpt-4o-mini-transcribe`) and comes back with punctuation and capitals. Needs an OpenAI key. On the Linux desktop the words appear while you speak; after Stop the app waits up to 8 seconds for the last of them, then the final text replaces the live words. If the live connection cannot be opened, the recording is sent when you stop, as before. After "Hey Zynk" on Android the phone decides by loudness where your sentence starts and ends, and since 2026-12-09 the service's own speech detector counts as well (KI-164; `OpenAiRealtime` passes on its speech-started and speech-stopped signals, `OpenAiDictation.ServiceEar` decides when such a turn is over): a quiet voice the phone's check missed is taken on the service's word, and ends when the service says the speech stopped and has words for it. A noise the service has no words for ends nothing, and with still no words when the 8 seconds are used up the turn closes as nothing said. Until then five such sentences in one afternoon were dropped before any model saw them.

### 🤝 Ensemble Mode

Query multiple AI models simultaneously and synthesize their responses into a consensus answer. Works with any combination of local and API models — no network required.

Ensemble is opened from System Controls, under **Advanced** (since 2026-12-11; before that a button beside Send). On the desktop it opens whatever model you are using; the window lists the local model beside the cloud ones. On a phone with a local model selected, the button says "Ensemble needs cloud models" and does not open. Not available in Child mode.

When a model declines a question (2026-12-06), a line above the combined answer says which models answered and which declined, counted by Zynkbot and not by a model; a model that declined does not write the combined answer when another answered; you can pick which model writes it ("Combined answer written by"); and an answer that was given is never dropped from the result.

**Best for:** fact-checking, catching hallucinations, contested questions, and any decision where you want more than one AI perspective before acting.

Every run is kept (2026-11-18): the question, the synthesized answer and each model's own reply are saved before the result is shown, so a window closed by accident loses nothing. **Earlier** in the Ensemble window lists the runs, newest first, on every synced device; the thread they live in is kept out of History, like the Quick questions thread. **Add to conversation** puts the question and the synthesized answer into the open conversation as one exchange, which is saved and synced like any other.

See [ENSEMBLE_MODE.md](../ENSEMBLE_MODE.md) for full documentation.

---

### ⚡ Quick question

A one-off question asked in its own window, without the conversation you have open (Matt, 2026-11-12). Since 2026-12-04 the window has a switch at the top, **Ask** or **Fix the text**: Fix sends the box in Editing mode, so a message you are about to send somewhere else comes back with grammar, spelling and clarity fixed and nothing else, ready to copy; your wording and tone stay, and nothing is remembered about you from it. The choice is kept for the next time. The **Quick** button sits under Send, on the phone and on the desktop, and opens empty each time; the question just answered is under Quick History. The window takes the whole screen on a phone and is a dialog on the desktop: type or dictate the question, tap Ask, and the answer streams in with a Copy button. The open conversation is not touched and whatever was typed in its box stays there. Memories are recalled as for any message, and the containment mode applies; no memories are made from a quick question (Matt, 2026-12-08: a quick question is usually about something that has nothing to do with you, and is kept out of everything else). A question that needs the web is searched at once, as a spoken question is, and the answer comes with its sources (2026-11-18). Every exchange is filed in one standing thread that only this window shows: **Quick History**, at the top beside Ask and Fix the text since 2026-12-08, lists the questions asked before, newest first, on every synced device. The thread is kept out of History and is never the one the Continue line offers. Since 2026-12-08 it is also answered without your memories (`no_recall` in `generate_reply`, for the thread `quick-questions-<user>`): nothing is recalled for a quick question and nothing is remembered from one.

---

### ▶ Tours and first-time setup

**Tours (since 2026-12-11).** Seventeen tours, one per feature, made of words on a screen that turn by themselves: no pictures and no video. A page that has a tour shows a **Tour** button in its heading; the **Tour** button at the top of Getting Started begins with the basics. Each can be paused and stepped, and ends with buttons to the two or three tours that follow from it. The words are in `FeatureTour.jsx`, a line to a screen. Each tour goes through every function of its page, not only the first steps (Matt, the same evening, of the Diet tour: "it doesn't actually explain all the functions"): Diet went from six screens to seventeen, and searching the web and timers have tours of their own, reached from the tours beside them.

**Setup.** The first run downloads the small models the memory needs and offers the model for the device. Its last screen says that Zynkbot works with that model and nothing more is needed. **Add a cloud model** walks through getting one key, OpenAI's: the account, the credit (5 dollars is the least OpenAI takes), the key, and a box to paste it into. The app checks the key with OpenAI before saving it and says which of three things is true: it works, OpenAI does not accept it, or it is right and the account has no credit yet.

---

### 📎 Image Attachments (Vision)

Attach images to any message when using a vision-capable cloud model.

**Supported formats:** JPG, JPEG, PNG, GIF, WebP, BMP

**Supported models:** Anthropic Claude, OpenAI, xAI Grok and Mistral. Local GGUF models do not read pictures; the app says so and asks for a cloud model.

**How to use:**
1. Click the 📎 attach button in the chat input
2. Select an image file
3. A thumbnail preview appears — type your question and send
4. The picture stays in the bubble as a thumbnail (tap to enlarge) while the thread is open; after a picture message the model writes a one-line record of what it showed, kept under the message. The newest three pictures go back to the model with the next turns, all or none, as long as the last picture arrived within the previous two turns, so "compare them" and "which looks better?" work; after that the one-line records carry on alone, until a message speaks of a picture ("look at that photo again", "what does the screenshot say?"), which sends the newest ones again however far back they are (2026-12-09). That is the page's rule, for a message typed or dictated in the app. A hands-free "Hey Zynk" turn sends no picture at all: the model gets the one-line records with the recent turns (`android_jni.rs`, `load_recent_turns`).
5. **The pictures of your five most recent threads are kept on the device (2026-12-09; Matt: "keep the pictures ... from the last five threads that were used, so that they're always available when they're needed if you reference them").** They are written to the app's own data folder (`thread_pictures`, one folder per thread) when the exchange is stored, and put back under their messages when the thread goes onto the page again: after a restart, opened from History, or continued after another device wrote to it. The read-only preview in History shows them as well. On the page they can be enlarged, saved to the gallery, and sent to the model again by the rule above. The five are the five threads last written to, counted over the threads History shows, whichever device wrote to them. A thread that falls out of those five loses its pictures for good, and its one-line records remain: the files are removed when the next exchange is stored on this device, when the app starts, or when the thread is next opened, whichever comes first. A deleted thread loses them at once. The pictures stay on the device that sent them: they are not synced to your other devices, not in the backup and not in any memory. A conversation in HIPAA mode keeps no thread, so it keeps no picture. The folder is not encrypted, like the rest of the app's data folder (`thread_pictures.rs`).
6. **What a picture shows goes into memory when you ask for it (2026-12-10).** "Save this", "Remember this for me", "Please keep the details" beside a picture: the app then reads the picture itself and stores what it shows about you as memories, with the names, addresses, dates and numbers as they are written there. They are ordinary memories: seen, edited and deleted in the Memory Manager, and synced like any other. Matt found the hole that day: he sent a screenshot of his business details and asked for them to be saved, the reply read the picture and said it was saving them, and nothing was stored. The step that lists the facts of a message (call 2 of the memory pipeline, `memory_prompts.rs`) was handed the typed words alone. Now the pictures the reply's model saw wait in memory for the message's job (`memory_jobs::hold_pictures`) and go to call 2 with it (`call_backend_with_pictures`). Three things make it dependable. The app decides when: only a message with a word that asks to keep something (`memory_prompts::asks_to_keep`: save, keep, remember, store, note, "don't forget", "for later", "on file" and the like) has its pictures read for memory, and then the job runs whatever the reply's own yes or no said, and however short the message is ("Please save this" used to be dropped as filler). The reply is told what the app does (`PICTURE_KEEP_LINE`), so it says "it is being saved" and neither refuses nor offers to leave the tax number out while the app keeps it. And without such a word nothing a picture shows can reach memory: the pictures stay out of call 2, as they always did, so a letter you only ask about is not harvested. With "keep" in a question that is not about memory ("should I keep this design?") the model judges, and kept nothing in six live runs. Not in HIPAA mode, a mode that keeps nothing, or the Quick window, where no memory is made at all. Measured on made-up pictures, Claude and GPT, three runs: see BENCHMARKS, section 5g.

**On Android:** tap 📎 to attach an image from your gallery, or use the camera icon to take a photo directly. Vision works with any supported API model (Claude, GPT-4o, Grok). Local GGUF models (desktop only) do not support vision.

**A text file too long for the model** (2026-12-09; `utils/fileTooLong.js`). A text file, PDF or Word document attached to a message is sent as text, and each model can read only so much in one message. When the attached text is more than the chosen model has room for, the message is not sent: the app says about how many words the file holds and about how many that model can read, the typed message and the file stay where they are, and it points to the Knowledge Base, where a long document is indexed and searched instead of read whole. Until then the app asked "Send anyway?"; Yes sent the file, and the reply then failed or ignored the end of it; No left the page waiting for a reply that never came, with the typed words gone.

---

## Advanced Features

### Hybrid Memory Search

Zynkbot uses parallel entity-based + semantic search for optimal memory retrieval.

**Two-pronged approach:**

1. **Entity-based search** (BERT NER)
   - Extracts named entities from your query (people, places, topics)
   - Searches for exact entity matches in memory database
   - Fast and precise for specific facts

2. **Semantic search** (embeddings)
   - Converts query to 384-dim vector
   - Finds semantically similar memories via cosine similarity
   - Great for conceptual questions

**Execution:**
- Entity extraction runs first (BERT NER), then embedding generation
- Results combined and ranked by weighted score: entity overlap 60%, semantic similarity 40%
- Best of both worlds: precision + semantic understanding

---

### Fact Extraction

Personal facts are taken from your messages by a separate model call after the reply, not by the reply itself (since 2026-10-24).

**Extraction pipeline:**
1. The reply says whether the message held anything to store (cloud models: a hidden `MEMORY: yes|no` line; local models: the next step decides)
2. A background call lists the personal facts in the message, up to three on the device and up to eight from a cloud model, one sentence each in the third person, keeping your words and every detail (names, places, dates, numbers); `NONE` when there is nothing
3. Each fact is stored as its own memory with:
   - Content (third-person): "Matt studied abroad in Tokyo in 2019"
   - Your message, kept as `original_text` (what you said)
   - Title: up to 50 characters
   - Event date, when the message says or clearly implies one
   - Namespace, tags, tone and the named things in it (from the same call on a cloud model; from the on-device name finder on a local model)
4. A third call classifies how the fact relates to similar memories already stored; facts from one message are linked to each other

**Extraction rules (as the prompt states them):**
- Only what the message states, nothing guessed
- One thing with its details is one fact: "I'm flying to Denver Thursday for my nephew's wedding" is one fact, not three
- What you ask is not a fact, but what you state while asking is ("Raspberry pie is my favorite. What's a good recipe?" holds one fact)
- Nothing from text you quote, paste, or ask to translate, rewrite, reprint or proofread; greetings and thanks are not facts
- Feelings count ("I've been feeling worn out this week" is stored)

**Guards against invention (small local models):** a fact that shares no content word with your message is dropped, as is a restatement of a fact already taken from the same message or a near-duplicate of one; a message produces at most three memories. Measured on the project's memory bench (2026-10-24): the on-device model found 66 of 69 expected facts with no junk memory from 26 no-fact messages; Claude found all 69.

---

### Contradiction Detection

<img src="../../assets/conradiction_modal.png" alt="Contradiction resolution modal" width="800">

Automatically detects when new information contradicts existing memories.

**How it works:**
1. New memory compared against existing memories semantically
2. If high similarity but conflicting content detected
3. **Contradiction Resolution Modal** appears, as a card that waits until it is answered: it shows on the next open or return to the app, and on a phone a notification "Zynkbot has a question about a memory" is posted when the app is off screen (2026-10-26). A likely update ("I traded the Civic in") asks "Is this an update?" instead
4. User chooses:
   - Keep old memory (discard new)
   - Keep new memory (the old one is kept as history, out of recall, and can be brought back with "Undo replacement")
   - Not a contradiction (both are true and unrelated — removes the contradiction edge)
   - Accept the contradiction (keeps both with the contradiction edge intact)
   - Resolve with explanation (stores an explanation memory linked to both via `resolves` edges)

---

### Entity Extraction

Named Entity Recognition (NER) using BERT for enhanced memory search.

**Extracts:**
- People names
- Organizations
- Locations
- Products/Technologies
- Dates and times

**Use cases:**
- "What did I say about Tesla?" - finds all Tesla-related memories
- "Who is John?" - retrieves all memories mentioning John
- Enhanced search precision for proper nouns

---

### Ephemeral Mode

Ephemeral mode is the idea of a session that writes nothing to the memory database: conversations feel normal but nothing is stored.

**Current status:**
In HIPAA mode the memory extraction pipeline does not run at all, so nothing is stored. There is no 8-hour expiry in the code: the `is_ephemeral` and `expires_at` columns mark passing facts in any mode (an errand, this week's trip), not HIPAA sessions. Ephemeral mode as a separate switch is not used anywhere in the application yet.

**Where this becomes useful:**
- **Guest / kiosk mode** — a shared device where each user gets full AI capability for their session but nothing should persist to the next user
- **Shift-based professional contexts** — clinical or service environments where per-shift memory clearing matches operational workflow
- **User-controlled sensitive sessions** — a planned toggle (not yet implemented) allowing any user to mark a single session as ephemeral without switching containment modes

**Note — conversation history vs. memory:** Ephemeral mode disables *memory storage* (extracted facts written to the database). It does not affect conversation history, which is a separate system. As of v1.0, Zynkbot has persistent conversation history (raw message log, searchable, resumable). **MemoryVault** (v2.0+) will add tamper-evident hash-chaining on top of the existing conversation history tables.

**Planned:** A manual ephemeral toggle accessible from session controls, allowing any user to disable memory storage for a single conversation without switching containment modes.

---

## Platform Features

### Pure Rust ML Stack

Zynkbot uses Candle framework for all machine learning:

- ✅ **No Python runtime** - Pure Rust, no Python dependency at any stage
- ✅ **Fast startup** - 2-3 seconds on modern hardware
- ✅ **Cross-platform** - Windows, Linux, macOS (untested), Android (Phase 1 beta); iOS planned

**ML stack:** Embeddings, safety classification, and NER all use Candle — pure Rust, no C++. Local GGUF chat model inference uses llama-cpp-2, which compiles C++ at build time. End users installing a pre-built binary need neither Python nor a C++ compiler.

**System models (auto-downloaded):**
- `all-MiniLM-L6-v2` - Embeddings (384-dim vectors)
- `toxic-bert` - Safety classifier
- `bert-base-NER` - Entity extraction

**Note on BERT NER:** Running `bert-base-NER` required implementing `BertForTokenClassification` in the Candle ML framework, which did not previously support it. This was contributed back to the Candle project, where it is awaiting merge: [candle#3212](https://github.com/huggingface/candle/pull/3212/changes/1dd2d2c70a41d2969f13d5aa5c512251dc353773).

---

### Tauri Desktop Application

Native desktop application with OS integration:

- ✅ **Not a web browser** - True native app
- ✅ **Native window** - OS-native chrome
- ✅ **File system access** - Direct file operations
- ✅ **Fast** - Rust backend, React frontend

---

### Privacy-First Architecture

**Core principles:**

1. **Local-first**: All data stays on your device by default
2. **No telemetry**: no usage analytics, no error reporting, no data harvesting. The one request the app makes on its own is a once-a-day version check (below), with a switch
3. **Transparent**: See exactly what AI remembers
4. **User control**: Edit, delete, export all data
5. **Optional APIs**: Cloud LLMs are opt-in, not required

**Data flows:**
- Memories: Local database (never sent to cloud)
- Deletion: a deleted conversation or memory is overwritten in the database file at the moment of deletion (SQLite secure_delete), not left in free space until the file is compacted
- Embeddings: Generated locally (Candle framework)
- API calls: Only when YOU choose API models
- Safety filtering: local toxic-bert (no cloud; Child mode also asks OpenAI's moderation service)

**What leaves your device (only if YOU enable):**
- Conversation prompts (if using API models like GPT-4, Claude)
- Web search queries, only when you tap a search (to your model's provider, Brave, your search server or DuckDuckGo)
- Voice dictation audio (only if you choose dictation through OpenAI; Vosk offline mode sends nothing)
- The name or barcode number of a packaged food, only if you check "Look up packaged foods online" in the Diet snap-in's Food log (2026-12-06): it goes to Open Food Facts with nothing else from your log, when such a food is logged or you press Search
- The name and amount of a food the food table has no numbers for or is not sure of (2026-12-08; unsure ones since 2026-12-09), to the cloud model you are already talking to, or to one you have a key for when you tap "Ask a cloud model for an estimate" in the Food log. Never with a model on the device chosen unless you tap that button. Only the dish and the amount are sent: no memories, no conversation.
- A once-a-day version check (2026-11-26): the app reads a small file on containai.ai that names the newest release and tells you when one exists. A beta copy is also told when a newer beta exists (from beta 3 on; the same file names the newest beta, and a copy of a full release is never offered one). The request carries the version you run and the platform (Android, Linux, Windows) and nothing else: no identifier, no account, nothing from your data. The site's ordinary server log then shows how many copies of each version are in use, which is all it learns. The switch is in the sidebar, under Help and documentation; off in HIPAA mode.

**What NEVER leaves your device:**
- Memory database
- Embeddings vectors
- Knowledge base documents
- ZynkSync/ZynkLink/ZChat traffic (local network only)

---

## License

Zynkbot is source-available. Personal, internal business, nonprofit,
educational, research, humanitarian, and other noncommercial uses are free.
Commercial distribution and commercial services require a separate license
(contact: matt@containai.ai).

See [LICENSE](../../LICENSE) for full terms.
