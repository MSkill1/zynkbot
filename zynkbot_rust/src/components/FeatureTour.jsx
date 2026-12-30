import React, { useState, useEffect } from "react";
import Icon from './Icon';
import { screenMs } from './BackupTutorial';
import { forThisCopy, useSellsHere } from '../utils/playCopy';

/**
 * A tour of each feature (Matt, 2026-12-11: "a button you can click to see a slideshow
 * of what each feature of the app is for and how to do it and use it and set it up",
 * with "some links to go to other ones at the bottom"). The same thing as the backup's
 * introduction: screens of words that turn by themselves, no pictures, so a tour weighs
 * nothing, never shows a layout that has since changed, and is corrected by editing a
 * line here. Each tour ends with two or three tours that follow from it.
 *
 * The wording is Matt's own (his review of 17 December 2026): a change to a sentence is put
 * to him first, and only typing slips are corrected without asking.
 *
 * Every sentence says something the app does today. A sentence here is a promise to a
 * newcomer: when a feature changes, its tour changes in the same commit.
 */
export const TOURS = {
  start: {
    title: 'The basics',
    screens: [
      "This is Zynkbot. As you talk to it, it remembers what you tell it about yourself. You are in control of what it knows, unlike commercial AI.",
      "Type in the box and press Send. Or tap the microphone, speak, and tap it again: as you dictate, your words go into the message box.",
      "What it learns about you stays on this device. You can see all of it, and correct any of it in the Memory Manager.",
      "Zynkbot's settings are called System Controls. On a phone, tap Settings beside Send. On a computer, click the round gear.",
      "Two buttons manage your conversations, located above the conversation window. New starts a fresh one. History holds your past conversations.",
      "Under each reply is a row of small buttons. An older reply shows them when you tap it. Copy copies the reply to your clipboard. Save keeps it as a document in the Zynkbot folder.",
      "Read aloud reads the response aloud. Report a problem lets you send a bug report to ContainAI. Please use it for bad responses - it helps improve Zynkbot.",
      "By the message box, the paperclip button attaches a picture or a file to your message. A picture needs a cloud model to read it.",
      "The Quick button opens a small window for a one-off question, outside your conversation.",
      "The Quick window can also fix text for grammar and spelling, or translate to or from another language. Then tap Copy, and paste it wherever you need it.",
      "Kits and Snap-ins give the memories a job: a to-do list, a grocery list, a kitchen etc. They are behind the Kits & snap-ins button, by the message box.",
      "Most pages have a Tour button. It plays a short slideshow about that feature, like this one.",
    ],
    related: ['memory', 'kits', 'conversations', 'model'],
  },
  memory: {
    title: 'Memory',
    screens: [
      "Zynkbot remembers what you tell it about yourself, and its understanding of you grows over time through regular use.",
      "After each reply it picks the personal facts out of what you said and keeps each one as a memory.",
      "To have something kept word for word, start your message with the words Remember this. Remember this, my friend Sally's kids are named Jacob and Samantha.",
      "A page called the Memory Manager lists every memory. Open it from System Controls.",
      "In the Memory Manager you can alter a memory, delete one, or add your own. You have complete control over what your Zynkbot knows about you.",
      "Search the list by a word, or choose a category. Check several memories to delete them together.",
      "Facts taken from the same message sit together, under the heading What you said. Tap the quote to read the whole message.",
      "Tap a memory to open its panel. The panel shows how it is linked to others: what it updates, what it contradicts, what it relates to.",
      "Passing things, like where you parked, stop being recalled after two weeks.",
      "When a new fact contradicts an old one, Zynkbot asks you which is right.",
      "The Memory Manager has a section called About me. It builds a report of what Zynkbot knows about you.",
      "The report has a timeline, your categories and tags, and the people and places you have mentioned.",
      "Another section of the Memory Manager, Storage, is where backup is set up.",
      "A backup is optional, and it is paid: $3 a month. The Backup tour explains what it is and why it costs.",
      "Storage also has a Clear All button. It deletes every memory on this device and on your paired devices, and a backup does not bring them back. It asks twice first.",
      "Grocery items, tasks and the food log are not in this list. Each is in its own kit's window.",
    ],
    related: ['backup', 'sync', 'conversations'],
  },
  conversations: {
    title: 'Conversations',
    screens: [
      "Each conversation is kept. Sophro, the model on the device, titles the conversation with the topics talked about.",
      "The title is at the top of the conversation. The pencil beside it lets you rename it. Tap a long title to see all of it.",
      "The New button starts a fresh conversation thread.",
      "The History button lists every conversation by day, with older months closed until you open them.",
      "In History, type a word to find every conversation that holds it. A tap opens one at the match, with the word marked.",
      "Each row in History has a pin. Tap it to keep that conversation at the top of the list.",
      "Zynkbot opens to the conversation you were in last, on any of your devices, unless you closed it with New.",
      "Beside the title is a button called Mode. It changes how Zynkbot answers you.",
      "Tool mode does only what is asked, without commentary. Debate mode debates back against a position you state. Debate mode remembers what you debated, in your memories, so you can debate again later without starting over.",
      "Editing mode only fixes what you dictate or type, for grammar and spelling. Translate mode puts it into another language.",
      "Premise mode takes what you state as true and reasons from it. With it on, say: accept that Atlantis existed. Zynkbot will reason assuming that fact.",
      "In Tool, Premise, Editing and Translate modes, nothing is learned about you.",
      "To remove a debate completely, delete those memories, or all of them, in the Memory Manager.",
      "Type it, or say it with Hey Zynk: save that as a document. The reply is kept as a file in the Zynkbot folder.",
      "Open a conversation in History. At its foot is a line, Advanced: a sealed copy of this conversation. Tap it, and the button Export a sealed copy appears.",
      "It saves the conversation as a hashed and signed file: change one word later, and a check shows it. Useful when you need to show that a record of a conversation has not been altered.",
    ],
    related: ['memory', 'kb', 'start'],
  },
  // Two tours since 2026-12-12 (Matt: "one for teaching the voice and one for using it"),
  // each leading to the other. The Voice page plays the first until the voice is taught.
  voiceteach: {
    title: 'Teaching Zynkbot your voice',
    screens: [
      "Hey Zynk answers only the voice it was taught. Until it has learned yours, Hey Zynk is ignored.",
      "That keeps a television, or someone else in the room, from setting it off.",
      "Turn it on: System Controls, then Voice, then switch on the wake word under Hey Zynk. The teaching window opens.",
      "Tap Start and say Hey Zynk twenty times, following the instructions, with the TV off. Wait for the count to move between each one.",
      "Keep the page open: nothing counts while it is closed. Take your time.",
      "Move around: facing the phone, facing away, from across the room. Vary how you say it: quick and slow, louder and softer.",
      "Teach each of your phones or tablets once. Every microphone is learned individually.",
      "Later a card will sometimes ask: Was that you? Each Yes or No teaches it more of your voice.",
      "It should improve over time, and ask less often.",
      "When the count is done, Hey Zynk is ready. The next tour shows how to use it.",
    ],
    related: ['voice', 'timers', 'todo'],
  },
  voice: {
    title: 'Using Hey Zynk and voice',
    screens: [
      "You can talk to Zynkbot without touching the phone.",
      "First it has to learn your voice. The tour Teaching Zynkbot your voice shows how.",
      "Wait for the green dot at the top of the screen. It shows the microphone is on and Zynkbot is listening.",
      "Say: Hey Zynk. The phone plays a chime. Then ask your question.",
      "When you stop talking you hear a second, different tone. Your words were sent.",
      "The answer is spoken aloud, and written into your conversation as well.",
      "It answers a question, or acts on a request, such as: remind me every month to check if that movie is streaming yet.",
      "Listening for Hey Zynk happens on the phone. So does turning your speech into text, unless you choose otherwise. Until you do, no sound leaves the phone.",
      "The Voice page has a switch called Start listening when the phone starts. With it on, Hey Zynk is ready again after a restart.",
      "A setting on the Voice page, Dictation Engine, chooses how speech becomes text.",
      "It can be done on the device, or by OpenAI, which adds punctuation but needs an OpenAI API key set up.",
      "Another switch on the Voice page, Speak replies in the app, has the answers to typed messages read aloud too.",
      "The setting called Voice for reading aloud chooses which voice you hear.",
    ],
    related: ['voiceteach', 'timers', 'todo'],
  },
  timers: {
    title: 'Timers, alarms and the stopwatch',
    screens: [
      "On the phone, Zynkbot has its own timer, alarm and stopwatch.",
      "Say or type: set a timer for ten minutes. Set an alarm for 7 30 AM. Start stopwatch.",
      "A timer rings with the screen off or the app closed, and says what it is. It rings for 30 seconds unless you stop it.",
      "Several can run at once. Each one shows above the message box.",
    ],
    related: ['voice', 'todo'],
  },
  model: {
    title: 'Models and keys',
    screens: [
      "The model you select is the AI that answers your messages. You choose which one.",
      "With the model on this device, your messages go to no AI company. However, that model, Sophro, is not as good at complicated tasks. It will keep improving as technology advances.",
      "A cloud model is stronger on hard questions. What you ask it goes to the company that runs it.",
      "A cloud model like ChatGPT or Claude needs an API key from its company. You pay that company by API usage, instead of a ChatGPT or Claude subscription. For everyday use that usually costs less.",
      "With an API key, the companies behind ChatGPT, Claude and Grok say they do not train their models on what you send, that they use it only to answer each question as it comes, and that they delete it within about 30 days. For Mistral, you have to enable this in your account settings.",
      "An API key is not like an account on their website. There the company keeps your chats and remembers you. With a key, each question stands alone, and Zynkbot keeps the history on your device.",
      "These are each company's policies, not something Zynkbot controls. What is important is that an API call is what businesses use so you can be pretty certain they're being honest about this or businesses would lose trust in them.",
      "To get a key, open System Controls, then Current Model, then Keys and servers. Under the company you want, press the button Get API key. It opens that company's website.",
      "There, create an account and add about $5 of credit. Each question uses a little of it, and you pay nothing more until it runs out. Copy the key the website gives you, come back to Zynkbot, press Add Key under the same company, and paste it in.",
      "Ollama is a free program that runs larger models on your own computer. If you have Ollama installed and it is running, Zynkbot will automatically detect it. In System Controls under Keys and servers, open Custom/Ollama, press Fetch Models, choose a model and save. Then pick Custom/Ollama as your model.",
      "Your paired phones can then use that model too. On the phone, under Keys and servers, open Ollama and tap Connect to Ollama. The phone uses the model selected on the desktop computer, and your messages go to no AI company.",
      "On the same page there is a line that says What will this cost? Tap it to see what you have used today and this month.",
      "Under Advanced there is a feature called Ensemble. It asks several models the same question, evaluates their responses for contradictions, hallucinations and consensus, and combines them into one answer.",
      "Use it for important questions, where you want multiple AIs to check each other's responses for accuracy.",
    ],
    related: ['containment', 'web', 'start'],
  },
  web: {
    title: 'Searching the web',
    screens: [
      "When a question needs current information, Zynkbot says so and offers a search. Nothing is searched until you tap.",
      "The card shows the words it would search for. You can change them first. You can uncheck the box next to search results if you prefer Zynkbot to automatically search without asking.",
      "When you ask by voice, using Hey Zynk, the search runs automatically.",
      "With a cloud model, the search runs through that company, on your key.",
      "With Sophro, the model on this device, it goes to DuckDuckGo, or to a search service you name under Keys and servers.",
      "Only the search words leave your device.",
      "Under the answer is a line called View search sources, with their number. Tap it to see the pages that were used.",
      "Put a web address in your message, and Zynkbot reads that page and answers from it.",
    ],
    related: ['model', 'kb'],
  },
  containment: {
    title: 'Safety modes',
    screens: [
      "Zynkbot has a setting called Containment Mode. It decides what Zynkbot will and will not answer. You set it, not a company.",
      "There are five modes to choose from.",
      "Sovereign mode is where it starts: it warns you about potentially harmful content, and blocks nothing.",
      "Guardian mode blocks dangerous content automatically.",
      "Child mode is the strictest and is meant for children. It needs an OpenAI key and the internet.",
      "Witness mode filters nothing at all.",
      "HIPAA mode is for health work. It stops a message that holds an identifier, such as a phone number, and keeps no conversation history.",
      "To change the mode, open System Controls, then Containment Mode.",
      "If you are a developer modes are part of Zynkbot's public code. Depending on your industry or project feel free to build a mode, or contact ContainAI to discuss development.",
    ],
    related: ['model', 'start'],
  },
  sync: {
    title: 'ZynkSync',
    screens: [
      "ZynkSync gives all your devices the same set of memories: your phone, your laptop, your computer.",
      "They talk to each other directly, over your own Wi-Fi. There is no cloud or Internet in between. There is no data collected. You can speak freely and edit what Zynkbot knows at any time.",
      "To pair two devices, open System Controls and then ZynkSync on both.",
      "On one, press Generate Code. It shows an address and a code.",
      "On the other, type in that address and that code. You do this once for each pair. The device that you enter the code into gets the memories from the device that generated the code.",
      "From then on, what you tell one device the others know. Conversations, memories, to-do lists, food logs etc sync too.",
      "The Rename button gives this device the name that your other devices see.",
      "The Chat button sends a note or a message from one of your devices to another. Useful for passwords or sharing other text between your devices.",
      "The Unsync button beside a device stops the syncing with it. Your memories stay where they are, on both devices.",
    ],
    related: ['link', 'backup', 'memory'],
  },
  link: {
    title: 'ZynkLink',
    screens: [
      "ZynkLink connects your Zynkbot with another person's Zynkbot, to pass files and to chat.",
      "It shares the files you choose. It does not share your memories.",
      "It is under System Controls, ZynkLink.",
      "On one device press Generate Code. On the other press Link to Device, and type in the address and the code.",
      "The ZynkLink page shows a folder called Files from this device. These are your files you are sharing with other people. What you put there, other linked devices can see and download from you.",
      "Each linked device has a folder there too, called Files from and its name. These are the files on another person's device that you can download to your Zynkbot folder on your device. Open it, and save what you want.",
      "To pick several files, press Select, or press and hold one on a phone.",
      "Then save them, send them to the Knowledge Base for indexing if you want your Zynkbot to read and be able to discuss the file you're downloading. (only works for certain file types)",
      "ZChat is a private chat between the two devices. Its messages are kept on those two devices and nowhere else.",
      "This is different from texting through a phone company like Verizon - no one sees the chats except you and the other person. Not even someone on the same Wi-Fi as you can see it.",
    ],
    related: ['sync', 'kb'],
  },
  backup: {
    title: 'Backup',
    screens: [
      "Zynkbot keeps your memories on your own devices. Nobody else holds a copy. No company holds a profile of you.",
      "So if your devices are lost or broken, your memories are gone with them.",
      "A backup is a second copy, kept somewhere safe, away from your devices.",
      "A backup is optional. You never have to use one. But without it, a lost device or an accident can take your memories for good.",
      "It holds your memories, your conversations and all your API keys.",
      "It is locked before it leaves this device, with a key only your devices hold. Whoever stores it cannot read it.",
      "Zynk Backup is our service for this. It keeps your locked copy on storage we rent from Cloudflare.",
      "Zynk Backup costs $3 a month, or $30 a year. That payment is how Zynkbot funds its further development.",
      "Zynk Backup is not open yet. Until it opens, its box is shown grayed. Beta testers can use it now for free.",
      "Open the Memory Manager and tap Backup. It walks you through the rest.",
      "Beside Backup is a Restore button. It brings everything back, on this device or on a new one. Memories already here are kept.",
      "Your paired devices share the key among themselves.",
      "Save a copy of the key somewhere safe as well. It is in the Memory Manager, under Storage, then Key.",
      "If every device is lost, that saved key is the only way to open the backup.",
      "When memories have changed since the last backup, Zynkbot reminds you once a week.",
    ],
    related: ['memory', 'sync'],
  },
  kb: {
    title: 'Knowledge Base - Your documents',
    screens: [
      "The Knowledge Base lets Zynkbot answer from your own documents. It contains the things you want your AI companion to know, and it could be about your work, travel plans, or anything.",
      "To add documents, open System Controls, then Knowledge Base. On a phone, the Add files button brings them in from the phone's own files.",
      "It reads basic text formats (.csv etc), PDF and Word documents, web pages saved from a browser, and code.",
      "A document needs to be indexed before Zynkbot can discuss it with you. You can always attach a file when you send a message without indexing, but indexing is good for ongoing conversation about something.",
      "Then tap the KB button under the message box. It turns green, and your next question is answered from your documents.",
      "Tap it again and it stays on for every question. A third tap turns it off.",
      "If your documents do not hold the answer, Zynkbot says so and does not make one up.",
      "The knowledge base page can sort the list of indexed files, and remove and add indexed files, and find a document by its name.",
    ],
    related: ['link', 'conversations', 'web'],
  },
  kits: {
    title: 'Kits',
    screens: [
      "A kit gives the memory a job: a grocery list, a kitchen, a to-do list.",
      "Turn kits on under System Controls, Kits. To-do is on from the first day.",
      "A kit asks a few questions when it goes on. You can change the answers later.",
      "The kits and snap-ins you have on are behind the Kits & snap-ins button, by the message box.",
      "Each one works in its own window. A few command phrases also work in the conversation, typed or by voice. Take a kit's tour to learn how it works.",
      "A paid kit is free for 7 days from the day you first turn it on. No card and no account.",
      "Turn a kit off and its buttons go. What it holds stays, unless you choose Forget everything from this kit.",
      "The Kits page shows, in full, what each kit tells Zynkbot.",
      "The Scanner kit reads a barcode with the camera and names the product. One tap puts it on the Grocery list or in the Kitchen.",
      "Diet is a snap-in, which is a bigger add-on than a kit. It is turned on the same way, under System Controls, Snap-ins.",
      "Snap-ins are more complex personal and professional additional add-ons to Zynkbot to help you with different things, and are usually a subscription. Zynkbot itself will always be free.",
    ],
    related: ['grocery', 'kitchen', 'todo'],
  },
  grocery: {
    title: 'The grocery list',
    screens: [
      "The Grocery kit keeps your shopping list.",
      "The grocery list takes a command phrase, not ordinary conversation. Type or say Hey Zynk: add milk to the grocery list. Or: add bananas and dish soap to the grocery list.",
      "For two of something, say the number with it: add 2 cans of soup to the grocery list.",
      "Ask: what's left on the grocery list? (as opposed to the to-do list) It reads back what you still need.",
      "Tap Kits & snap-ins, then Grocery. A window shows what you need, by section of the store. You can type an item straight into it.",
      "In the store, check off each thing as it goes into your cart. Uncheck it to put it back.",
      "When you finish, tap Done shopping. With the Kitchen kit on, what you bought goes into your kitchen.",
    ],
    related: ['kitchen', 'todo', 'diet'],
  },
  kitchen: {
    title: 'The kitchen',
    screens: [
      "The Kitchen kit knows what food and ingredients you have, and what you have cooked.",
      "When it goes on, check what you have in four lists: cupboard, fridge, freezer and spices.",
      "Tap Kits & snap-ins, then Kitchen. A window shows everything in your kitchen.",
      "To add something, open its list in that window and type it in the box. In the freezer, each thing has a count: tap + when one goes in, − when one comes out.",
      "Check a box in that window when you run out of something, and it goes on the Grocery list.",
      "At the foot of the Kitchen window, tap the green button called What can I make tonight? It proposes three meals from what is in your kitchen. If a meal needs one or two more things, it says what.",
      "At the foot of the Kitchen window is a button called Meal prep.",
      "Tap it and Zynkbot suggests dishes worth cooking in a large batch, from what is in your kitchen. Pick one to get the recipe, and freeze what you don't eat.",
      "The Kitchen is only as accurate as what you tell it. When you use something up, check its box in the Kitchen window, or answer when the Kitchen asks.",
      "After you cook, add the dish in the section called Meals you made. Its leftovers count as food for four days.",
      "Tap Leftovers under a dish to keep them longer, or to clear them.",
      "After a meal made from a recipe, the Kitchen asks: Save this to your recipes? Answer No and the dish is not kept. Or save it as it was, or with a note on what to do differently.",
      "When Zynkbot gives you a recipe worth keeping, tap Save recipe under it.",
      "Saved recipes are kept in the Kitchen window, in the section called Recipes.",
      "The kit comes with one recipe, one-pan chicken and potatoes, to show how a saved recipe looks. You can remove it or add your own.",
    ],
    related: ['grocery', 'diet', 'kits'],
  },
  todo: {
    title: 'To-do and reminders',
    screens: [
      "The To-do list keeps your tasks, and reminds you of them.",
      "The To-do list takes a command phrase, not ordinary conversation. Say or type: remind me to call the dentist. It goes on the list at once.",
      "Tell your Zynkbot to remind you at a specific time, and the phone rings then: remind me to walk at 1 pm today. Or: remind me to walk in 20 minutes.",
      "A task can come back: remind me to take my pills every day at 8 am.",
      "You can tell Zynkbot to repeat a task every day, every week on a day you name, every other week, every month or every year.",
      "Or fill in a form. Open the To-do list and tap New reminder.",
      "The form sets the name, the day and time, how often it repeats, your notes, and what it says aloud.",
      "When a task is done, check it off in the To-do list.",
      "A finished task moves to a section of the list called Done. Put back returns it to the list. Clear done empties that section.",
      "To remove a task, tap the ✕ beside it in the To-do list.",
      "A removed task is kept for a week, under Taken off the list, in case you want it back.",
    ],
    related: ['voice', 'timers', 'grocery'],
  },
  diet: {
    title: 'Diet',
    screens: [
      "Diet helps you eat the way you have decided to eat. You set your goals, tell Zynkbot what you eat, and it keeps count for you. You can delete your food log history at any time.",
      "Set it up once under System Controls, Snap-ins. Give it your way of eating, such as keto or high-protein, and your daily goals for calories, carbs, protein and fat. Leave any of them empty.",
      "Then open the Food log: tap Kits & snap-ins, then Diet. In the box that reads What did you eat?, type or dictate what you ate: 2 eggs, 3 slices of bacon. It logs the food and shows where your day stands.",
      "With a cloud model chosen, a whole sentence works in that box too: I had two eggs and three slices of bacon for breakfast.",
      "With the Kitchen kit on, the green button called What can I make tonight? in the Kitchen window proposes meals that fit what is left of your goals for the day from what's in your kitchen.",
      "The Food log shows your day as bars against your goals, and the last thirty days under Progress. Open it under Kits & snap-ins, Diet.",
      "If an entry is wrong, tap it and fix it. A food you eat often can be saved as a favorite. After that, one tap adds it to your day.",
      "Also in the Food log: scanning a barcode, My foods with a Forget button, a place for your weight, saving the log as a file, and Delete food log history. The Scanner kit comes free with the Diet snap-in subscription. (free during beta)",
      "Plain foods, like eggs, chicken or rice, are in the USDA food table inside the app. Their numbers come from that table, not from the AI.",
      "A restaurant dish or a brand, like Applebee's fish and chips, is not in that table. If you check the box Look up packaged foods online, Zynkbot looks it up at Open Food Facts, a public database. If it is not there either, a cloud model can estimate it, and the entry says it is an estimate.",
      "Your log stays on your devices and syncs between them.",
    ],
    related: ['kitchen', 'grocery', 'kits'],
  },
};

export const tourTitle = (id) => TOURS[id]?.title || '';

/** Which tours this device has started at least once. A page's Tour button pulses until
 *  its tour is among them (Matt, 2026-12-18: an indicator for someone new, "like the tour
 *  button is pulsing"). Kept on the device only. */
const PLAYED_KEY = 'zynkbot_tours_played';
export function tourPlayed(id) {
  try { return JSON.parse(localStorage.getItem(PLAYED_KEY) || '[]').includes(id); } catch (_) { return false; }
}
function markTourPlayed(id) {
  try {
    const seen = JSON.parse(localStorage.getItem(PLAYED_KEY) || '[]');
    if (!seen.includes(id)) localStorage.setItem(PLAYED_KEY, JSON.stringify([...seen, id]));
  } catch (_) { /* storage refused: the button keeps pulsing, nothing else is lost */ }
  try { window.dispatchEvent(new CustomEvent('zynk-tour-played', { detail: id })); } catch (_) { /* no window */ }
}

/** Ask the app to play a tour, from anywhere: the app listens for this in one place. */
export function playTour(id) {
  if (!TOURS[id]) return;
  markTourPlayed(id);
  try { window.dispatchEvent(new CustomEvent('zynk-tour', { detail: id })); } catch (_) { /* no window: nothing to play on */ }
}

const overlay = { position: 'fixed', inset: 0, zIndex: 4500, background: '#1e1f2e', display: 'flex', flexDirection: 'column', color: '#f8f8f2' };
const round = { background: 'none', border: '1px solid #44475a', color: '#f8f8f2', width: '44px', height: '44px', borderRadius: '50%', fontSize: '1.1rem', cursor: 'pointer', display: 'flex', alignItems: 'center', justifyContent: 'center' };
const solid = { background: '#50fa7b', border: 'none', color: '#282a36', fontWeight: 'bold', fontSize: '0.95rem', padding: '12px 20px', borderRadius: '8px', cursor: 'pointer', minHeight: '44px' };
const plain = { background: 'none', border: '1px solid #44475a', color: '#f8f8f2', fontSize: '0.95rem', padding: '12px 20px', borderRadius: '8px', cursor: 'pointer', minHeight: '44px' };

/**
 * Plays one tour. `tourId` names it; `onGo(id)` moves to a related tour from the last
 * card; `onClose` ends it. An id with no tour shows nothing.
 */
export default function FeatureTour({ tourId, onGo, onClose }) {
  const sellsHere = useSellsHere();
  const tour = TOURS[tourId];
  // One past the last screen is the closing card with its buttons.
  const [at, setAt] = useState(0);
  const [playing, setPlaying] = useState(true);
  const count = tour ? tour.screens.length : 0;
  const end = at >= count;

  // A new tour starts at its first screen, playing.
  useEffect(() => { setAt(0); setPlaying(true); }, [tourId]);

  useEffect(() => {
    if (!tour || !playing || end) return undefined;
    const t = setTimeout(() => setAt((n) => n + 1), screenMs(forThisCopy(tour.screens[at], sellsHere)));
    return () => clearTimeout(t);
  }, [tour, at, playing, end, sellsHere]);

  if (!tour) return null;
  const related = (tour.related || []).filter((id) => TOURS[id] && id !== tourId).slice(0, 3);

  return (
    <div style={overlay} role="dialog" aria-label={`Tour: ${tour.title}`}>
      <style>{'@keyframes zynk-intro-in { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }'}</style>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '16px' }}>
        <div style={{ color: '#9aa5c4', fontSize: '0.95rem', paddingLeft: '6px' }}>{tour.title}</div>
        <button style={round} onClick={onClose} title="Close" aria-label="Close the tour"><Icon name="close" /></button>
      </div>
      <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', padding: '0 28px', textAlign: 'center' }}>
        {end ? (
          <div key="end" style={{ animation: 'zynk-intro-in 0.5s ease', display: 'flex', flexDirection: 'column', gap: '12px', alignItems: 'center', width: '100%', maxWidth: '420px' }}>
            <div style={{ fontSize: '1.4rem', lineHeight: 1.4, marginBottom: '6px' }}>That is {tour.title === 'The basics' ? 'the basics' : tour.title}.</div>
            {related.length > 0 && <div style={{ color: '#9aa5c4', fontSize: '0.9rem' }}>See next:</div>}
            {related.map((id, i) => (
              <button key={id} style={{ ...(i === 0 ? solid : plain), width: '100%' }} onClick={() => onGo && onGo(id)}>{TOURS[id].title}</button>
            ))}
            <button style={{ ...plain, width: '100%' }} onClick={() => { setAt(0); setPlaying(true); }}><Icon name="again" /> Play it again</button>
            <button style={{ ...plain, width: '100%', border: 'none', color: '#9aa5c4' }} onClick={onClose}>Done</button>
          </div>
        ) : (
          <div key={`${tourId}-${at}`} data-testid="tour-words" aria-live="polite" style={{ animation: 'zynk-intro-in 0.6s ease', fontSize: 'clamp(1.3rem, 5vw, 1.9rem)', lineHeight: 1.45, maxWidth: '640px' }}>
            {forThisCopy(tour.screens[at], sellsHere)}
          </div>
        )}
      </div>
      {!end && (
        <div style={{ padding: '16px 20px 28px', display: 'flex', flexDirection: 'column', gap: '16px', alignItems: 'center' }}>
          <div style={{ display: 'flex', gap: '6px' }} aria-hidden="true">
            {tour.screens.map((_, i) => (
              <span key={i} style={{ width: i === at ? '18px' : '6px', height: '6px', borderRadius: '3px', background: i <= at ? '#8be9fd' : '#44475a', transition: 'width 0.3s' }} />
            ))}
          </div>
          <div style={{ display: 'flex', gap: '18px', alignItems: 'center' }}>
            <button style={{ ...round, opacity: at === 0 ? 0.35 : 1 }} disabled={at === 0} onClick={() => setAt((n) => Math.max(0, n - 1))} title="Back" aria-label="Back one screen">
              <span style={{ display: 'inline-flex', transform: 'rotate(180deg)' }}><Icon name="chevron" /></span>
            </button>
            <button style={{ ...round, width: '56px', height: '56px', borderColor: '#8be9fd' }} onClick={() => setPlaying((p) => !p)} title={playing ? 'Pause' : 'Play'} aria-label={playing ? 'Pause' : 'Play'}>
              <Icon name={playing ? 'pause' : 'play'} />
            </button>
            <button style={round} onClick={() => setAt((n) => n + 1)} title="Next" aria-label="Next screen"><Icon name="chevron" /></button>
          </div>
        </div>
      )}
    </div>
  );
}
