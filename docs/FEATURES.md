# Zynkbot Features Guide

**What Zynkbot does, and how to use each part.**

New here? Most pages in the app have a **Tour** button that walks through that page. This guide is the reference behind the tours.

---

## Core Features

### 🧠 Persistent Semantic Memory

Zynkbot remembers what you tell it about yourself, in a database on your own device. Your memories are not kept in any cloud.

**How it works:**
1. After each reply, Zynkbot decides whether your message held a personal fact.
2. If it did, a background step lists the facts: up to three per message with the model on your device, up to eight with a cloud model. Each one becomes its own memory, with a title and the date it happened when you said one.
3. Your message is kept beside the memory, as what you said.
4. Each new memory is linked to the memories it updates, contradicts or relates to.
5. When a later question touches something you told it, the matching memories are handed to the model.
6. Under each reply you can see exactly which memories were used.

**Three kinds of memory:**
- **Your memories**: facts from your own messages.
- **Foundational memories**: what Zynkbot knows about itself. They are searched, together with the built-in guides, when you ask about Zynkbot or one of its features.
- **Knowledge Base**: documents you add. They are kept apart from your personal memories.

**What you can do:**
- See, edit and delete every memory in the Memory Manager.
- Search by content, tag or category.
- See which memories shaped each reply.

#### The Remember: command

Start a message with "Remember this", and the fact after it is saved word for word. `Remember:` with a colon does the same.

- **"Remember this"** is typed or spoken, and no colon has to be said. Start with "Remember this" and go on with the fact: "Remember this, the gate code is 4471", or as dictation writes it, "remember this the gate code is 4471". The words after "Remember this" are saved word for word. With a colon ("Remember this: ...") anything may follow. Without one, the fact has to be three words or more, and it may open with any word: "Remember this, Ruth's kids are Ana and Theo". "Hey Zynk" may stand in front. "Remember this number", "Remember this for later" and "Remember this song by the Beatles" are ordinary messages, because there "this" points at something else. In the Editing and Translate modes, where what you send is text to work on, "Remember this" is not a command; `Remember:` with its colon is.
- **It always stores.** The memory is kept whatever the automatic decision says, and even when it contradicts an older memory. The older one stays, and you can settle the two in the Memory Manager.
- **The model has no veto.** The text goes straight to storage. If a model declines the request in its reply, the memory is stored anyway. The model can advise and warn; your data is governed by you.
- **It works in every conversation mode.** Capitals do not matter: `remember:` and `REMEMBER:` work.
- **By voice,** say "remember colon" and then the fact, in the app or after "Hey Zynk". Dictation often mishears "colon", so close sounds such as "remember colin" are accepted too.
- **A few words may stand in front.** "Gate code remember: 4471" is the command too: up to six words may come before `remember:`, typed, or said as "remember colon". The whole message is then saved word for word, so the words in front stay with the fact. With only a polite word in front, as in "Please remember: ...", the words after the colon are saved, as with the plain command. A sentence about remembering, such as "I can't remember: ..." or "Do you remember: ...", is an ordinary message. In the Editing and Translate modes the command has to be the first word of the message.
- **Finding them later.** The Memory Manager has a **Remembered on request** checkbox, and the About me report opens with **You asked me to remember**.

**Do not store passwords or API keys this way.** A memory can be recalled into a prompt and sent to whichever model you are using, so a secret saved as a memory can leave the device. An encrypted vault for secrets, walled off from memory, is on the roadmap.

---

### 🧰 Kits

A kit is a ready-made use of Zynkbot's memory for one everyday job, such as a shopping list. A kit that is on adds:

- instructions the model follows while the kit is on
- a place of its own for what it stores
- a few opening questions
- a window of its own, opened from the **Kits & snap-ins** button by the message box

A kit has no permissions of its own, and what it tells Zynkbot is shown in full on the Kits page. A kit sends nothing anywhere by itself. If you use a cloud model, the kit's lists go to that model with your message, like the rest of the conversation.

**Some kits and snap-ins are paid, and none of them is needed to use Zynkbot.** Memory, sync, voice, the knowledge base and everything else in this guide are free, and so are the To-do list and the Grocery kit. A paid kit or snap-in is an extra: the app says what it is for and what it costs before you switch it on, and the money pays for the work on Zynkbot.

**How you use one:**
- **Turn it on** under Kits in System Controls. A snap-in such as Diet is turned on the same way, on the Snap-ins page.
- **Answer its opening questions** once. You can change the answers later.
- **Turn it off** and its instructions and buttons go away at once. What it stored stays.
- **Forget everything from this kit** deletes all it stored, on every device.

**Paid kits and free days:**
- A paid kit or snap-in is free for 7 days from the day you first switch it on. No card and no account are needed.
- The free days are one trial across your paired devices. No day is counted while the store is not open.
- A paid kit that is off opens a page that says what it does, what it costs and why it is paid.
- The only thing a kit ever sends to ContainAI is a purchase code, once, when you enter it.

**The Kits & snap-ins button.** The kits and snap-ins that are on sit behind one **Kits & snap-ins** button by the message box. Tap it for one button each. One that is switched off is not in it. A kit with one ready-made message runs it at once; a kit with several shows them. What a kit asked when you switched it on, such as a way of eating or your usual store, is changed or emptied on the kit's card: System Controls, then Kits or Snap-ins, then **Your answers**.

**What a kit holds is not a memory.** List items, tasks, dishes, recipes and food log entries live in their kit's own window. They stay out of the Memory Manager and out of recall. They sync between your devices and are part of the backup.

**A few short commands are done by the app itself.** "Add milk to the grocery list", "remind me to call the plumber" and "what's on my to-do list?" are carried out by Zynkbot's own code, not by the model, so they work the same with a small model on a phone as with a cloud model. Everything else a kit does is done in its own window. An ordinary sentence in the conversation, such as "we're out of milk", is a message like any other and changes no list.

#### The To-do list

The To-do list is on from the first day.

**What to say:**
- "Add call the dentist to my to-do list" or "remind me to renew my passport" adds a task.
- "Don't let me forget to call the plumber" adds one too.
- Checking a task off and taking one off the list are done in the To-do window.
- "What's on my to-do list?" reads the list.

**The To-do window** has a checkbox for each task, **Done** with Put back and Clear done, and **Taken off the list**, which keeps a removed task for a week. The list is the same on your paired devices. You can switch this kit off on the Kits page like any other.

#### Reminders

A task with a time reminds you.

- **Say a time:** "walk at 1 pm today", "remind me at 3 pm to call the vet", "tomorrow at 9", "in 20 minutes", a weekday or a date.
- **On a phone** it rings like an alarm, with "Reminder: Walk" over the lock screen, and leaves a notice. It rings when the app is closed.
- **On a computer** the reminder shows while the app is open.
- **To cancel it,** check the task, take it off the list, or press **Clear time**.
- "Remind me to check the oven in 2 minutes" counts from the moment you asked, not from the end of the reply.

**Repeating reminders.** Say how often, with a clock time:
- every day, every morning, every night
- every Friday, every Monday and Thursday, every weekday, every weekend
- every other Friday
- every month on the 1st, or monthly on the last day
- every year on March 3

A repeating task that you check waits under **Comes back** until its next time. **Stop repeating** keeps the task and ends the repeat.

**The reminder form.** **New reminder** in the To-do window opens a form with the name, a day, a time, Repeat, Notes, and What it says aloud when it rings. The pencil on a task opens the same form for that task. Notes and the spoken line are set in the form only, not by voice.

**Good to know:**
- An hour with no AM or PM: one to six is taken as afternoon and seven to eleven as morning. "Every night at 9" is 9 PM.
- A month too short for its day rings on its last day.
- The time is local, so nine o'clock stays nine when the clocks change.
- "Call mom every Sunday", with no clock time, is a plain task with no reminder.
- Some repeats are not supported: every so many days or months ("every other day", "every three months"), "the first Monday of every month", by the hour, and two times in one day. Such a task goes on the list with no reminder, and the reply says so.

#### The Grocery kit

The Grocery kit keeps a shopping list. It is free.

**What to say:**
- "Add milk to the grocery list" or "add bananas and dish soap to the grocery list" adds items. This is a command phrase: it starts with "add" and ends with "to the grocery list", so the list has to be named.
- "What's on my grocery list?" reads it back, in the order of the store's sections.
- Checking an item off, taking one off and putting one back are done in the list window.

**The list window.** Tap **Kits & snap-ins**, then **Grocery**, to open it:
- Items still needed are grouped by store section, with a checkbox each.
- A check in the store moves the item to **In the cart**. **Done shopping** marks everything in the cart as bought.
- If the cart still holds things the next day, Zynkbot asks "Did you finish shopping?" and changes nothing until you answer.
- A line at the top adds an item by hand.
- **Bought before** shows what you bought and when, with a + to put it back on the list.
- **Taken off the list** keeps a removed item for a week, with Put back.

**Amounts.** "2 Powerade zero", "a dozen eggs", "2 pounds of chicken" and "one pound of chicken" are read as an item and an amount. In the window each item has a plus, and a minus once there are two. An amount with a unit, such as "2 pounds", is shown beside the item and has no plus: to change it, type the item again with the new amount. An amount holds for one trip to the store: an item you bought comes back on the list without it. A name that only begins with a number, such as "7 up" or "2% milk", is left alone.

**Sections.** The app knows the store section of about 430 common items and files them by itself.

#### The Kitchen kit

The Kitchen kit knows what is in your kitchen and helps you decide what to cook. It is a paid kit, bought once.

- **Setting up.** When it goes on you fill in four checklists: cupboard, fridge, freezer and spices. After that it follows what you buy on the Grocery list and the boxes you check in the Kitchen window when you run out of something.
- **The Kitchen window** lists everything in your kitchen. Check a box when you run out of something and it goes on the Grocery list. The box unchecks by itself when you buy the item and tap Done shopping. The ✕ removes an item from the kitchen for good.
- **What can I make tonight?** This is the green button at the foot of the Kitchen window. Tap it and Zynkbot proposes three meals from what you have, within your way of eating, allergies and refusals. Where a meal needs one or two more things, it names them. You can also give it a recipe and ask for it keto, or for two.
- **Running low.** An item you add to the Grocery list while the kitchen still holds it is marked "running low", and the kitchen still counts it as there. To say it is gone, check its box in the Kitchen window.

**Meals you made.** Type a dish into the Kitchen after you cook it, or tap I made it under a recipe. When the dish has a saved recipe, the Kitchen asks "Save this to your recipes?" Answer No and the dish is not kept once its leftovers are gone. Or save it as it was, or with a note on what to do differently. The note becomes the last line of the recipe, where you read it the next time you cook the dish. A dish you only typed has no recipe and is not asked about.

**Leftovers.** A dish you made counts as food in the fridge for four days. Tap "Leftovers, clears Thursday" under the dish to keep it ten more days, keep it until told, or mark it finished. **Froze it** moves the leftovers into the freezer.

**The freezer** keeps a count of each thing, with − and + beside it. Tap + when one goes in and − when one comes out. To add something new, type it in the box under the list, with the number first for more than one: "3 chilis".

**Still there?** Every thing in the fridge and the freezer carries the day it came in. After a week in the fridge or three months in the freezer, a box headed "Still there?" stands near the top of the Kitchen window, with a line for each such thing, for example "eggs" and under it "in the fridge since December 14". Tap **Yes** and the thing stays, and it is not asked about again until it comes in anew. Tap **Gone** and it comes off its list; nothing goes on the Grocery list. **All still there** answers Yes for every line at once. Until a thing is answered, What can I make tonight? and Meal prep suggest nothing from it. The checkbox under the lists turns the asking off. The cupboard and the spices are never asked about.

**Meal prep.** At the foot of the Kitchen window, **Meal prep** asks Zynkbot for two or three dishes worth cooking in a large batch from what is in your kitchen. For each it says what it uses, what you would have to buy, and about how many portions it makes. Nothing goes on the Grocery list for a suggestion. Say or type which one you want, "the chili", and you get its recipe for the large batch, with what is missing. With a cloud model and the Grocery kit on, the missing things go on your Grocery list then; the model on your device names them and leaves the list to you. After you cook the dish, add it under Meals you made. The Kitchen lists what the dish is named for, such as the ground beef, and you set what is left of each: lower the freezer's number, check Used up, or check Buy more to put it on your Grocery list. Then it asks how many portions went in the freezer. That many go into the freezer's list under the dish's name, and each one is a dinner with no cooking.

**Recipes:**
- The Save recipe button under a recipe keeps the recipe from the conversation, word for word. The I made it button beside it puts the dish under Meals you made, keeps the recipe as well if it is not saved yet, and opens the Kitchen, which asks "Save this to your recipes?" The dish there has a Recipe link, so you can cook it again.
- Asking in a sentence does not save a recipe. The app says so under the reply and names the button.
- The kit comes with one recipe, one-pan chicken and potatoes, made from things on its own starting lists. It shows how a saved recipe looks, and you can remove it.
- The Recipes section of the Kitchen window lists them, with Change, Remove, and **Add a recipe** for one you paste or type. Tap a name to read the recipe as it was saved.
- Saving the same recipe twice keeps one copy. A name already taken is never overwritten: the new one becomes "Chili 2".

#### The Scanner kit

The Scanner kit reads a barcode and tells you what the product is. It is a paid kit, bought once, and it comes with the Diet snap-in: switching Diet on switches the Scanner kit on too.

- On a phone it uses the app's own scanner. On a computer you type the number.
- From the result you can put the product on the Grocery list, put it in the Kitchen if you already have it, add it to the Food log, or give it a name of your own.
- A lookup makes one request to Open Food Facts, a free public database kept by a non-profit. Only the barcode number is sent, along with your internet address, as with every internet request.
- The camera's frames are read inside the app. They are never saved and never sent.
- A barcode you named before is answered from the device, with no request.
- It covers packaged food from most countries, and little that is not food.
- With the kit off, no request is made.

#### The Diet snap-in

The Diet snap-in is a food log with your own daily goals. It is a paid snap-in, switched on from Snap-ins in System Controls.

**Logging:**
- Open the Food log: tap **Kits & snap-ins**, then **Diet**. In the box that reads "What did you eat?", type or dictate what you ate: "2 eggs, 3 slices of bacon". Each food goes into the day's log with its calories, carbohydrate, protein and fat.
- With a cloud model chosen, a whole sentence works in that box too: "I had two eggs and three slices of bacon for breakfast." The sentence goes alone to that model, which lists the foods. A list typed as a list asks no model.
- The numbers come from the USDA food table inside the app, 7,793 foods. The model names the foods and the app does the arithmetic.
- Give the amount when it matters ("1 cup hash browns"). Without one, a usual serving is counted.
- To log for another day, go to that day with the arrows at the top of the Food log first.
- Nothing about Diet is done in the conversation.

**Your goals** are yours to set: a way of eating if you follow one, and daily numbers for calories, carbs, protein and fat. For a keto or low-carb way of eating, or with **Count net carbs** checked, carbs are counted net of fiber.

**Correcting the log:**
- Tap an entry to change the amount, pick a different food, type the numbers from a package, or remove it.
- A correction is kept. The numbers you typed are used the next time you log that food, until you press "Forget my numbers for this food".

**The Food log window.** Tap **Kits & snap-ins**, then **Diet**, to open it:
- the day as bars against your goals, and the entries by meal
- a box to add an entry, and the last seven days
- **Favorites**: foods you keep with their amounts, to log again with one tap
- **My foods**: the numbers kept for your foods, each with Forget
- **Progress**: thirty days of calories against your goal. Weight is optional
- **The log as a file**: every entry saved as a spreadsheet file in the Zynkbot folder on the device

**Made dishes.** The USDA table lists single foods. About sixty common dishes, such as chili, lasagna and sandwiches, use a typical recipe's numbers and are marked "Check this".

**Packaged foods and brands.** This is off until you check **Look up packaged foods online** in the Food log.
- With it on, a food the table is not sure of is looked up at Open Food Facts when you log it.
- A lookup sends the food's name or its barcode number and, as every internet request does, your internet address. Nothing else from your log is sent.
- A product is taken without asking only when you named its brand. Otherwise the entry says several products match, and you tap to choose.
- The numbers there are typed in by volunteers. Compare them with the label on the package.
- On Android, **Scan a barcode** opens the app's own scanner.

**Estimates for a dish the table does not have:**
- With a cloud model in use, the app asks that model for an estimate. Only the dish and the amount are sent: no memories and no conversation.
- The entry says it is an estimate, by which model, and what the model assumed.
- An estimate is for that one entry. If the numbers look right, open it and press **Save**: they are then used each time you log that food.
- With a model on the device, nothing is asked. The entry is logged with no numbers, and the reply tells you to tap it and fill them in. **Ask a cloud model for an estimate** on the entry is there if you have a key.

Diet works without the Kitchen kit. With both on, "What can I make tonight?" keeps to what is left of your day.

---

### 📂 Namespace Categories

Every memory gets a **namespace**: a category label that Zynkbot picks from the memory's content. You use it to sort and filter memories in the Memory Manager.

**The categories:**
`personal`, `work`, `career`, `health`, `family`, `education`, `technology`, `science`,
`philosophy`, `politics`, `travel`, `achievements`, `biography`, `kitchen`, `hobbies`

- The Memory Manager has a category filter.
- You can change a memory's category when you edit it.
- Categories are labels, not folders. You cannot make your own yet.

**Planned:** categories of your own, and containment modes of your own.

---

### 🔒 Containment Modes

A containment mode sets how much Zynkbot filters. It is enforced by the app's code, not by the model.

| Mode | Safety Level | Use Case | Blocked Categories |
|------|-------------|----------|-------------------|
| **Guardian** | Moderate | General use, blocks severe harm | Violence, sexual, self-harm, weapons |
| **Child** | Strict | For minors, blocks all unsafe content | All unsafe categories |
| **Sovereign** | Warnings only (the default) | Warns but doesn't block | None (warnings only) |
| **Witness** | No filtering | Full freedom, no restrictions | None |
| **HIPAA** | Healthcare-oriented | Stops a message with an identifier in it, removes identifiers from recalled text, refuses medical advice requests | A message holding an identifier; diagnosis, dosing and treatment requests |

**How the filtering is done:**
- A small safety model runs on your device, offline. Nothing is sent anywhere to be checked.
- It looks for violent crimes, self-harm, sexual content, child exploitation, dangerous advice and hate speech.
- It is fast enough that you do not notice it.

**Child mode** is the exception. It uses OpenAI's moderation service and needs an OpenAI key. The models that run on a device today can be tricked by a clever child, so the stricter check is used where a child's safety is at issue.

**HIPAA mode:**
- **Ten kinds of identifier are checked:** record or member number, card number, SSN, phone, email, labeled birth date, street address, ZIP, IP address, and a name introduced as a patient's.
- **A typed message that holds one is not sent.** The reply says what was found, and nothing of the message is logged, stored or sent.
- **Recalled text is cleaned.** Identifiers are removed from memories and Knowledge Base text before the model sees them, and the reply says what was removed.
- **It matches patterns; it does not understand.** A name with nothing to mark it is not removed.
- **No memories and no conversation history** are kept in this mode.
- **Kits and snap-ins are off.** A plain request for a task is answered by the app itself: "Kits and snap-ins are off in HIPAA mode. Nothing was saved."
- **No voice goes through OpenAI.** Dictation runs on the device, and replies are not read aloud in the app.
- **An audit log** is written each day in the app's data folder, under `logs/hipaa_audit/`.
- **A medical disclaimer** is added to replies about health.

Zynkbot is not HIPAA-certified. See the [HIPAA Security Integration Guide](architecture_and_development/HIPAA_SECURITY_INTEGRATION_GUIDE.md) for what the mode does, its known limits and what a real deployment needs. The same design can be extended to other regulated fields, such as law and finance.

---

### 🖥️ LLM Backend Configuration

Zynkbot runs on a model on your own device, and can also use cloud models with your own keys. You can switch between them in the middle of a conversation without losing anything.

The keys are on the Current Model page: the gear, **Current Model**, then **Keys and servers**. Each provider has its own fold, and its header says "Configured" or "Not set".

<img src="../assets/settings.png" alt="Settings and API configuration">

#### Option 1: A model on your device (the default)

- No key, no account, and it works with no internet.
- A fresh install offers the Zynkbot model at the end of setup, on every platform. It is a 2.4 GB download. "Later" leaves a Download button on the Current Model page.
- The Current Model page lists the model files on the device with their sizes, with **Move to…** and **Remove** for each.

**Adding another model file (`.gguf`):**
- **On a computer:** **Add Models** on the Current Model page opens the models folder. Put the file there.
- **On a phone:** put the file in the Zynkbot folder, open the ZynkLink file list, and tap **→ Models**.
- **From a linked device over Wi-Fi:** browse its files in ZynkLink and tap **→ Models** on the file. No internet is involved.

**Which model:**
- **The Zynkbot model, Sophro** (2.4 GB): phone-sized and fast, and tuned for Zynkbot's memory work.
- **Gemma 4 12B** (7.1 GB): the pick for a computer with the memory for it.
- Others are offered during setup, each with its measured strengths and weaknesses. See [MODELS.md](MODELS.md).

**Speed:** with a graphics card, replies take 2 to 30 seconds. Without one they take 15 to 90 seconds.

#### Options 2 to 5: Cloud models, with your own key

| Provider | Models | Where to add the key |
|---|---|---|
| OpenAI | GPT | Keys and servers, OpenAI |
| Anthropic | Claude | Keys and servers, Anthropic |
| xAI | Grok | Keys and servers, xAI |
| Mistral | Mistral | Keys and servers, Mistral |

- Choose the model from the drop-down in the conversation. Your memories work with all of them.
- A cloud model receives your message, the memories recalled for it, the recent conversation and the lists of any kit that is on. Your memory database itself stays on the device.
- DeepSeek's cloud service is not offered, because of its data policy. A model from any country that runs on your device is a different matter: your messages go to no company.

#### What the cloud models cost you

Under **Keys and servers**, the link **What will this cost?** opens a page that begins with **What you have used**:
- today, this month and last month in dollars
- this month by model, with the number of calls and the tokens sent and received

Good to know:
- The dollar figures are worked out from each provider's list prices, and the page says from which day.
- Each device counts only the calls it made itself. Only counts are kept: nothing of what was asked or answered.
- Dictation sent to OpenAI is not counted. It is billed by the minute.
- The bill itself is on the provider's own page, and the section links to it.

#### How much of a conversation a model reads

- **A cloud model** is handed the whole conversation up to about 80,000 characters. Past that, the oldest messages are left out, and the model is told so. Your first message of the conversation always goes along, so the model can say how it began.
- **The model on the device** reads the last eight messages.
- Asked for something from the part it cannot see, a cloud model says it is further back than it can see, and that the search in Conversation History finds it.
- Memory keeps short facts from your own messages. It does not keep a recipe, a list or a letter the model wrote. That text stays in History, unless a kit saved it, as the Kitchen does with recipes.

---

### 💬 Conversation History

Every exchange is saved in a database on your device. History is the record of what was said. It is separate from memory, which holds the facts taken from it.

**Open it** with the **History** button at the top of the conversation.

**Finding a conversation:**
- Conversations are grouped: Current thread, Pinned, Today, Yesterday, This Week, then by month. Each group opens and closes with a tap.
- **Search** looks in the titles and in every message of every conversation. Capitals do not matter.
- A result opens at the newest message that holds the text. A bar at the foot shows "1 of 7", with arrows to the other matches.
- On a computer, **Ctrl+F** opens History with the cursor in the search box.
- A date filter narrows the list.

**Working with a conversation:**
- **Resume** loads a past conversation back into the chat.
- **Pin** keeps a conversation in the Pinned group at the top.
- **Delete** removes one conversation. **Clear All**, at the foot of the list, removes every one, after asking.
- **Titles.** A conversation names itself after the third exchange and keeps the title current. The title is a short list of the topics talked about, such as "Brake noise, dinner for six, passport renewal". Only the model on the device does this, so nothing is sent anywhere to make a title. **Name it** in the header does it on demand. A title you typed is never changed. Tap a long title to see all of it; tap again to fold it back. History shows every title whole.

**Where you left off.** Zynkbot opens to the conversation you were in last, on any of your devices. **New** closes that conversation: it is not opened again by itself on any device, and it stays in History.

**A sealed copy.** At the foot of an opened conversation, **Export a sealed copy** writes a file with the text and a seal made with a key kept on the device.
- The seal shows that nothing in the file has changed since it was sealed, and which device sealed it. It does not prove the date to anyone else: the time in it is the device's own clock. Sending the file to someone the same day is what fixes the date.
- A computer writes the file to `Documents/Zynkbot/seals`. A phone keeps no copy. After sealing it offers **Save on this phone**, which opens Android's own Save screen where you pick the folder, and **Send it**, which opens the share sheet.
- **Check a sealed copy** opens a file and says whether it is unchanged. Any copy of Zynkbot can check a seal.
- Zynkbot sends a sealed copy nowhere.

**In HIPAA mode** no conversation history is written.

**Planned:** MemoryVault, a way to verify that no record in the history has been altered.

---

### 🎭 Conversation modes

A conversation mode changes how the model answers, not what it can see. The **Mode** control is to the right of the conversation title. A mode stays on until you set it back to Normal or reload the app.

| Mode | What it does | Learns about you |
|---|---|---|
| Normal | The usual Zynkbot: warm, direct and honest. Nothing extra is sent. | Yes |
| Tool | Does what is asked and nothing more. No commentary, no suggestions. | No |
| Debate | Challenges weak reasoning and names the weakest point; argues the other side when asked. | Yes |
| Premise | Takes what you state as true for this conversation and reasons from it, no fact-checking. | No |
| Editing | Fixes grammar, spelling and clarity only; keeps your wording, tone and meaning. | No |
| Translate | Translates what you send into the language you choose. Only the translation comes back. | No |

- **Tool, Premise, Editing and Translate store nothing about you.** A pasted paragraph is someone's words to be fixed or translated, and a premise is true only for the sake of the argument.
- `Remember:` still stores in every mode.
- **Editing and Translate recall no memories either.** The model gets the text and the instruction, which is also what makes them fast.
- **In Editing and Translate, what you send is text to work on, not a request to the app.** "Remind me to call the plumber" is corrected or translated; it is not put on your To-do list.

**Translate.** Choose Translate and a **To:** picker appears under the Mode control. Pick the language once; the app keeps it on that device.

- Text in any other language comes back in the language you picked.
- Text already in that language comes back in English, so you can paste a reply you received and read it.
- With a cloud model you can follow up: "more formal" or "shorter" changes the last translation.
- The model on the device translates plain sentences, but less well than a cloud model. It returns some very short phrases unchanged, and it does not take follow-up instructions.
- A conversation mode is not a containment mode. A mode is instructions to the model. Containment is enforced in code.

---

### 💾 Save a reply as a document

Any reply can be kept as a file. Three ways:

1. Press **Save**, beside Copy under the reply.
2. Say or type "save that as a document", or "save that as a document called Outreach plan".
3. Ask for the writing and the saving in one sentence: "make a document called Outreach plan with a list of those sites".

- The file is Markdown, named from what you called it, or else from the reply's first heading or first words.
- It goes in the Zynkbot folder: in Documents on a computer, and on a phone the place the Files app shows as "Zynkbot".
- A second document with the same name becomes "Outreach plan 2".
- Nothing is sent anywhere.
- To have Zynkbot answer from the document later, add it to the Knowledge Base.
- Changing a saved document by talking is not there yet. It is on the roadmap.

---

### 📚 Knowledge Base

<img src="../assets/Kbase.png" alt="Knowledge Base interface">

Add your own documents, and Zynkbot can answer from them.

**Adding a document takes two steps:**
1. **Add the file** on the Knowledge Base page, under System Controls. On Android, tap **Add files**.
2. **Index it.** Zynkbot reads the file and builds a searchable index in its own database. Until a file is indexed, Zynkbot cannot see what it says. Indexing runs on your device and sends nothing anywhere.

**File types:** text and Markdown, JSON, code, PDF, HTML pages saved from a browser, and Word documents (.docx and .doc).

**The 📖 KB button,** under the message box:
- **One tap:** search your documents for the next message. The button turns green, **KB on**.
- **Two taps:** keep it on for every message. The button turns orange, **KB Locked**.
- **Three taps:** off.

**It will not make things up from your documents.** With KB on:
- If your documents hold the answer, the model answers from those passages and quotes the line it relied on.
- If the matches are weak, or there are none, the reply says so in its header, and the model does not pass off general knowledge as coming from your documents.
- No memory is made from a reply that had no strong match, so an invented answer cannot become a stored fact.

**Good for:** recipes, notes and procedures, company policies and technical documents, research papers, and code.

---

### 🔎 Web Search

When a question needs current information, the model says so, and a card offers the search with a query you can edit. Nothing is searched until you tap it. Hands-free, the search runs without asking.

**Where the search goes depends on the model you are using:**
- **Claude, GPT, Grok or Mistral:** the search runs through that provider's own search tool, on your key. The pages it used are listed under "View sources". The provider bills each search on its own price list.
- **A model on the device, or a cloud model whose key is not set:** results come from the first of these that is set up in Keys and servers: a Brave Search key, the address of a SearXNG search server, or, with neither, DuckDuckGo.
- **When DuckDuckGo blocks a search,** which it does after a burst of searches from one address, the search runs once through a cloud provider you have a key for, and the answer says so. With no key, Zynkbot reports the block instead of saying "no results".

The query leaves your device in every case. Nothing else does. For a search with a model on the device, the pages are read on your device.

**Reading a page you point at.** Put a web address in your message, such as "what does containai.ai say about pricing?", and Zynkbot fetches that page on your device and answers from it. No search is involved. It reads up to two addresses per message and works with every model. A site that refuses automated visits is reported as such.

---

### 🎛️ Memory Manager

<img src="../assets/MemManager.png" alt="Memory Manager interface" width="800">

The Memory Manager is where you see and manage everything Zynkbot remembers about you. Open it from System Controls: **Memory Manager** is the first row.

- **Search and filter** by content, category or tag.
- **Edit** a memory in place, or **delete** one or many at once.
- **Grouped by message.** The facts taken from one message sit together under "What you said". Tap the quote to read the whole message.
- **Relationships.** A memory's panel says in words what it updates, contradicts or relates to. The graph window shows the same as a picture. See [Memory Relationships](architecture_and_development/MEMORY_RELATIONSHIP_GRAPH.md).

**Labels you will see:**
- **EXPIRED**: a passing fact, such as a parking level or an errand, leaves recall two weeks after its day. It stays listed, with a **Keep** button.
- **REPLACED**: a memory that a newer one took the place of. **Undo replacement** brings it back.
- **DONE**: a plan you confirmed as done. **Not done after all** brings it back into recall.

---

### ✅ Check-in questions (experimental)

When something you said you would do, such as an errand or a purchase, is about to leave memory after its two weeks, Zynkbot asks once whether it happened, quoting your own words.

- The question appears above the conversation at the start of a session, at most once a day.
- **Done** keeps the memory as history. **Not yet** keeps it for two more weeks. **Never mind** deletes it. The ✕ leaves it alone.
- Long-term plans are never asked about.
- It is not asked in Child or HIPAA mode.
- It is asked on one of your devices, not on each.
- Switch it off under System Controls, Experimental, "Ask about old plans".

---

### 🪞 About me (memory report)

Tap **About me** in the Memory Manager for a report of what Zynkbot knows about you. It is read straight from the database on your device. No model is asked, and nothing leaves the device.

**What it shows:**
- **You asked me to remember**: what you stored with `Remember:`
- the numbers: memories, links between them, conversations and the dates they cover
- a **timeline** of when things happened, by month
- **categories** and **tags**. Tap a tag to see its memories
- **people, places, organizations and things**
- **heard hands-free**: memories stored from "Hey Zynk", so a line the television said can be found and deleted
- **tone**, and the **most recent** memories

Every line that names a memory opens it for editing or deleting. **Copy as text** puts the whole report on the clipboard.

---

### 🔗 Networking Features

<img src="../assets/link_and_sync.png" alt="ZynkLink and ZynkSync interface" width="800">

Your devices work together over your own network. See [NETWORKING_FEATURES.md](NETWORKING_FEATURES.md) for the full account.

- **ZynkSync** keeps memories and conversations the same on your paired devices.
- **ZynkLink** shares files between paired devices. Each device has its own folder, **Files from this device**, and can look into the folders of its linked devices. **Select** in a file list acts on several files at once.
- **ZChat** sends messages from device to device.
- **Backup** keeps an encrypted copy of your memories, conversations and keys outside your devices, with a reminder once a week when memories have changed.
- **Zynk Backup** is not open yet. It is a backup that ContainAI keeps for you, locked on your device before it leaves, so there is no storage to set up. Until it opens, its box in the Memory Manager is grayed. Beta testers can use it now for free: tap "Beta testers: try Zynk Backup now" under the box and sign in with an email address. Signed in, the box has a link, "Delete my account": it removes every backup stored with us and your email address, stops a subscription, and signs your paired devices out; the memories on your devices stay as they are.

What goes to ContainAI: the once-a-day check for a new version, which has a switch; a kit's purchase code, once, when you enter it; your email address and your encrypted backup, when you sign in to Zynk Backup; and a problem report, when you press **Send to ContainAI** in Report a problem. Nothing else.

---

### 🗣️ Hey Zynk: a wake word that learns your voice (Android)

"Hey Zynk" asks a question hands-free, one question per wake.

- **Two checks, both on the phone.** A wake-word model decides whether the words were said, and a voice profile decides whether it was you. No audio leaves the phone for either check. Together they keep a television or another person from setting it off most of the time, not every time.
- **Said after a pause.** "Hey Zynk" counts when it comes after a short break in your talking. In the middle of a sentence it is ignored, so your own conversation sets it off less often. If it does not answer, stop for a moment and say it again. Each phone learns from your own wakes how this sounds through its microphone.
- **Teach it your voice** on the Voice page: say "Hey Zynk" twenty times. If twenty are not enough, it asks for ten more. Each phone is taught once, through its own microphone.
- **"Was that you?"** When the phone hears the words but is not sure of the voice, and the screen is on, a card appears for ten seconds with Yes and No. Yes starts listening at once and teaches the profile that try. No teaches it what is not you.
- **It gets better with use.** The card appears often in the first days on a new phone, and seldom once the phone knows you.

**What gets an answer:**
- A question or a request, always.
- With a cloud model, also words that follow on from the last reply: a correction, a comment, or an answer to what it asked.
- Other statements, television and words said to someone else get no answer.

To talk something over with the phone's own model, open the app and use the microphone button. The full account is in the [Android guide](ANDROID_USER_GUIDE.md), sections 3 and 5.

---

### ⏱️ Timer, alarm and stopwatch

Zynkbot has its own, typed or hands-free after "Hey Zynk".

**What to say:**
- "Set a timer for ten minutes", "check timer", "cancel the ten minute timer"
- "Set an alarm for 7 30 AM", "check alarms", "cancel the 7 30 alarm"
- "Start stopwatch", "check stopwatch", "stop stopwatch", "reset stopwatch"

**On Android:**
- A timer rings with the screen off or the app closed, says what it is, and rings for 30 seconds unless stopped.
- Stop it with the Stop button or from the notification. "Hey Zynk" cannot be heard over the ring.
- Several can run at once. Each shows above the message box and as a notification, both with Cancel.
- It needs Android's "Alarms & reminders" permission for Zynkbot, offered on the Voice page. Without it, the phone's clock app takes the command.

**On a computer,** timers run inside the app and ring only while it is open. Alarms are for phones only.

More in the [Android guide](ANDROID_USER_GUIDE.md), section 4.

---

### 🕒 The time and the date, answered by the app

"What time is it?", "What's the date?" and "What day is it?" are answered from the device's own clock, at once, with no model involved. This works on every device, typed or spoken.

A question with a place or an event in it, such as "what time is it in Tokyo" or "what day is Christmas", goes to the model as usual.

---

### 🎤 Dictation

The mic button turns speech into text in the message box.

- Tap it again to stop, or let it stop by itself: it ends 60 seconds after the last new word, and after 3 minutes at most.
- The words so far go into the box either way.

**Two engines,** chosen on the Voice page under System Controls:
- **Offline (Vosk), the default.** It runs on the device with no internet, and no audio leaves it. The text is lowercase with no punctuation.
- **OpenAI.** The recording goes to OpenAI and comes back with punctuation and capitals. It needs an OpenAI key. On the Linux desktop the words appear while you speak.

---

### 🤝 Ensemble Mode

Ensemble asks several AI models the same question at once and combines their answers into one.

- **Open it** from System Controls, under **Advanced**.
- **On a computer** it can mix the model on the device with cloud models. **On a phone** it needs cloud models.
- **When a model declines,** a line above the combined answer says which models answered and which declined. An answer that was given is never dropped.
- **You can choose** which model writes the combined answer.
- **Every run is kept.** **Earlier** in the Ensemble window lists past runs on every synced device.
- **Add to conversation** puts the question and the combined answer into the open conversation.
- It is not available in Child mode.

**Best for:** fact-checking, catching a model's mistakes, contested questions, and any decision where you want more than one AI's view.

See [ENSEMBLE_MODE.md](ENSEMBLE_MODE.md) for the full account.

---

### ⚡ Quick question

A one-off question in its own window, apart from the conversation you have open. The **Quick** button is under Send.

- **Ask** answers a question. Type or dictate it, and the answer comes with a Copy button.
- **Fix the text** returns your text with grammar, spelling and clarity fixed and nothing else, ready to copy. Your wording and tone stay. A dictated text is tidied as well: a run-on sentence is split into sentences, a sentence that does not make sense is repaired, and fillers, false starts and punctuation words that were spoken aloud, such as "period", are taken out. Under the three choices, Fix the text has a checkbox, "Add paragraph breaks, for a longer text or a post". Checked, a longer text comes back in paragraphs with an empty line between them, a new one where the subject changes; a text of a sentence or two stays as it is.
- **Translate** returns your text in the language you pick beside it, and nothing else. Text already in that language comes back in English.
- **Your open conversation is not touched,** and what you had typed in its box stays there.
- **Nothing is recalled and nothing is remembered.** A quick question is answered without your memories, and no memory is made from it.
- **A question that needs the web** is searched at once, and the answer comes with its sources.
- **Quick History,** at the top of the window, lists your earlier quick questions on every synced device. They are kept out of the main History.

---

### ▶ Tours and first-time setup

**Tours.** There are eighteen tours, one per feature. Each is made of words on a screen that turn by themselves, with no pictures and no video.
- A page that has a tour shows a **Tour** button in its heading.
- The **Tour** button at the top of Getting Started begins with the basics.
- A tour can be paused and stepped, and ends with buttons to the tours that follow from it.

**Setup.** The first run downloads the small models that memory needs, and offers the model for the device. Zynkbot works with that model and nothing more is needed.

**Add a cloud model** walks you through getting one key, OpenAI's: the account, the credit, the key, and a box to paste it into. The app checks the key before saving it and tells you which of three things is true: it works, OpenAI does not accept it, or it is right and the account has no credit yet.

---

### 📎 Image Attachments (Vision)

Attach a picture to a message when you are using a cloud model. Models on the device do not read pictures, and the app says so.

**Formats:** JPG, PNG, GIF, WebP and BMP. **Models:** Claude, GPT, Grok and Mistral.

**How to use it:**
1. Tap the 📎 button by the message box and choose a picture. On Android you can also take a photo with the camera button.
2. A small preview appears. Type your question and send.
3. The picture stays in the conversation. Tap it to enlarge it.

**Follow-up questions.** The newest three pictures go back to the model with your next messages, so "compare them" works. Later, mention a picture ("look at that photo again") and the newest ones are sent again. A hands-free "Hey Zynk" question sends no picture.

**Where pictures are kept:**
- The pictures of your five most recent conversations are kept on the device, so they are still there after a restart.
- A conversation that falls out of those five loses its pictures for good. A one-line note of what each showed remains.
- Pictures stay on the device that sent them. They are not synced, not in the backup and not in any memory.
- The folder is not encrypted, like the rest of the app's data folder.
- In HIPAA mode no picture is kept.

**Saving what a picture shows.** Say "save this" or "remember this for me" with a picture, and Zynkbot stores what the picture shows about you as ordinary memories, with the names, dates and numbers as written. Without such words, nothing a picture shows goes into memory.

**Getting the text out of a picture.** A cloud model can read the words in a photo, a screenshot or a scanned page and give them back as text you can copy.
1. Attach the picture, type "Give me the text in this picture" and send.
2. The reply is the picture's text. Tap **Copy** under the reply and paste it where you need it.

Two conversation modes do this without a question. In **Editing** mode a picture sent with nothing typed comes back as its text with the spelling and grammar corrected, and in **Translate** mode it comes back as its text in the language you chose. Check names and numbers against the picture, because a model can misread small or blurred print. The picture goes to the company whose model you use, like any picture you send.

**A file too long for the model.** A text file, PDF or Word document attached to a message is sent as text. If it is longer than the model can read, the message is not sent: the app says about how long the file is and points you to the Knowledge Base, where a long document is searched instead of read whole.

---

## Advanced Features

### Hybrid Memory Search

Zynkbot finds the right memories for a question in two ways at once.

1. **By name.** It picks out the people, places and things in your question and looks for memories that mention them. This is fast and precise for specific facts.
2. **By meaning.** It compares the sense of your question with the sense of each memory. This finds memories that use different words for the same idea.

The two results are combined, with a name match weighted 60% and meaning 40%. Both run on your device.

---

### Fact Extraction

Personal facts are taken from your messages by a separate step after the reply, not by the reply itself.

**What becomes a memory:**
- Only what your message states. Nothing is guessed.
- One thing with its details is one fact. "I'm flying to Denver Thursday for my nephew's wedding" is one fact, not three.
- A question is not a fact, but what you state while asking is. "Raspberry pie is my favorite. What's a good recipe?" holds one fact.
- Feelings count. "I've been feeling worn out this week" is stored.
- Nothing is taken from text you quote, paste, or ask to have translated, rewritten or proofread.
- Greetings and thanks are not facts.

**What each memory holds:** the fact in the third person, your own message, a title, the date it happened when you said one, a category, tags, your tone, and the people, places and things it names.

**Guards for small models.** A fact that shares no word with your message is dropped, and so is a repeat of a fact already taken. One message makes at most three memories with the model on the device, and at most eight with a cloud model. A cloud model given room writes one memory for each fact; held to three, it squeezed several facts into one long sentence.

---

### Contradiction Detection

<img src="../assets/conradiction_modal.png" alt="Contradiction resolution modal" width="800">

When something new conflicts with an existing memory, Zynkbot asks you instead of guessing.

A card shows both memories and waits until you answer. On a phone you get a notification when the app is off screen. A likely update, such as "I traded the Civic in", asks "Is this an update?" instead.

**Your choices:**
- **Keep the old memory** and discard the new one.
- **Keep the new memory.** The old one is kept as history, out of recall, and can be brought back with "Undo replacement".
- **Not a contradiction:** both are true and unrelated.
- **Accept the contradiction:** keep both, marked as conflicting.
- **Resolve with an explanation,** which is stored and linked to both.

---

### Entity Extraction

Zynkbot recognizes the names in what you say: people, organizations, places, products, and dates and times. It uses them to find memories precisely.

- "What did I say about Tesla?" finds every memory about Tesla.
- "Who is John?" finds every memory that mentions John.

---

### Foundational Memories (System Knowledge)

Foundational memories hold what Zynkbot knows about itself: what it is, how it works and its design principles.

- They are searched when your question is about Zynkbot or one of its features.
- They are kept in the same database as your memories and are hidden from the Memory Manager, so your own view stays clean.
- An organization can add knowledge of its own field to them. That is done in the database directly and is described in the developer notes.

---

### Ephemeral Mode (planned)

An ephemeral session would feel normal and store nothing. It is not a switch in the app yet.

- Today, HIPAA mode stores no memories and no conversation history.
- Planned: a switch that turns memory off for one conversation, in any mode. It would suit a shared device, shift work, or a single sensitive conversation.

---

## Platform Features

### Pure Rust ML Stack

Zynkbot's machine learning runs on the Candle framework, in Rust.

- **No Python** at any stage.
- **Fast startup:** 2 to 3 seconds on modern hardware.
- **Platforms:** Windows, Linux and Android. macOS is untested. iOS is planned.

**The small models,** downloaded at first run:
- `all-MiniLM-L6-v2` for search by meaning
- `toxic-bert` for the safety filter
- `bert-base-NER` for recognizing names

The chat model on the device runs on llama.cpp. If you install a ready-made build, you need neither Python nor a compiler.

**A contribution to Candle.** Running `bert-base-NER` needed a part that Candle did not have. It was written for Zynkbot and contributed back to the Candle project, where it is awaiting merge: [candle#3212](https://github.com/huggingface/candle/pull/3212/changes/1dd2d2c70a41d2969f13d5aa5c512251dc353773).

---

### Tauri Desktop Application

On a computer, Zynkbot is a real desktop application, not a page in a web browser.

- A native window, drawn by the operating system
- Direct access to files
- A Rust core with a React interface

---

### Privacy-First Architecture

**Principles:**
1. **Local first.** Your data stays on your device unless you choose otherwise.
2. **No telemetry.** No usage analytics, no error reporting, no data harvesting. The one request the app makes by itself is a once-a-day version check, which has a switch.
3. **Transparent.** You see exactly what the AI remembers.
4. **Your control.** Edit, delete and export all of it.
5. **Cloud models are a choice,** not a requirement.

**What never leaves your device:**
- your memory database and its search index
- your Knowledge Base documents
- ZynkSync, ZynkLink and ZChat traffic, which stays on your local network

**What leaves your device, and only if you turn it on:**
- **Your conversation,** when you use a cloud model.
- **A search query,** when you tap a search. It goes to your model's provider, Brave, your search server or DuckDuckGo.
- **Dictation audio,** if you choose the OpenAI engine. The offline engine sends nothing.
- **The text of a reply,** when you have it read aloud in the app. It goes to OpenAI. A hands-free answer on a phone is spoken by the phone itself.
- **The place in a weather question.** It goes to Open-Meteo, with nothing else.
- **Your messages, in Child mode.** They are checked by OpenAI's moderation service.
- **A packaged food's name or barcode number,** if you check "Look up packaged foods online" in the Food log, or scan a barcode. It goes to Open Food Facts, with nothing else from your log.
- **A dish and its amount,** when the food table has no numbers for it and a cloud model is asked for an estimate. No memories and no conversation go with it.
- **Your backup,** if you set one up. It is encrypted on your device before it leaves.

**The version check:**
- Once a day the app reads a small file on containai.ai that names the newest release, and tells you when there is one.
- The request carries the version you run and the platform, and nothing else: no identifier, no account, nothing from your data.
- The site's ordinary server log then shows how many copies of each version are in use. That is all it learns.
- A beta copy is also told when a newer beta exists.
- A copy built for the Google Play Store is told of no newer version: the Play Store brings its updates, and the website's file cannot be installed over that copy. It still reads the file once a day, for the model lists below.
- The same file can carry the current lists of cloud models for Claude, GPT, Grok and Mistral, with their prices. The list in **Current Model → Keys and servers** and the figures on the cost page then stay current between releases. When a company whose key you saved has a newer model, System Controls says so once, with a button to switch. Zynkbot never switches the model by itself. The request stays the same: the version and the platform, nothing else.
- The switch is at the foot of System Controls, below the Advanced line. The check is off in HIPAA mode.

**Deleting.** A deleted conversation or memory is overwritten in the database file at the moment you delete it. It is not left behind in free space.

---

## For developers

The design notes behind these features, with the measurements, the reasons and the names in the code, are in [FEATURE_NOTES.md](architecture_and_development/FEATURE_NOTES.md).

---

## License

Zynkbot is source-available. Personal, internal business, nonprofit,
educational, research, humanitarian, and other noncommercial uses are free.
Commercial distribution and commercial services require a separate license
(contact: matt@containai.ai).

See [LICENSE](../LICENSE) for full terms.
