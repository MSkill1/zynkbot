import React, { useState, useEffect } from "react";
import Icon from './Icon';
import { screenMs } from './BackupTutorial';

/**
 * A tour of each feature (Matt, 2026-12-11: "a button you can click to see a slideshow
 * of what each feature of the app is for and how to do it and use it and set it up",
 * with "some links to go to other ones at the bottom"). The same thing as the backup's
 * introduction: screens of words that turn by themselves, no pictures, so a tour weighs
 * nothing, never shows a layout that has since changed, and is corrected by editing a
 * line here. Each tour ends with two or three tours that follow from it.
 *
 * Every sentence says something the app does today. A sentence here is a promise to a
 * newcomer: when a feature changes, its tour changes in the same commit.
 */
export const TOURS = {
  start: {
    title: 'The basics',
    screens: [
      "This is Zynkbot. You talk to it, and it remembers what you tell it about yourself.",
      "Type in the box and press Send. Or tap the microphone, speak, and tap it again: your words go into the box.",
      "What it learns about you stays on this device. You can see all of it, and correct any of it.",
      "The settings are on a page called System Controls. On a phone, tap Settings beside Send. On a computer, click the round gear.",
      "Two buttons manage your conversations. New starts a fresh one. History holds the old ones.",
      "Under each reply are two buttons. Copy copies the reply. Save keeps it as a document in the Zynkbot folder.",
      "The paperclip button attaches a picture or a file to your message. A picture needs a cloud model to read it.",
      "The Quick button opens a small window for a one-off question, outside your conversation.",
      "The Quick window can also fix a text you wrote, or translate one. Then tap Copy, and paste it wherever you need it.",
      "Ask what time it is, or the date, and the app answers at once from its own clock.",
      "Kits give the memory a job: a to-do list, a grocery list, a kitchen. They are behind the Kits & snap-ins button, by the message box. The Kits tour explains them.",
      "Most pages have a Tour button. It plays a short slideshow about that feature, like this one.",
    ],
    related: ['memory', 'kits', 'conversations', 'model'],
  },
  memory: {
    title: 'Memory',
    screens: [
      "Zynkbot remembers what you tell it about yourself, and its understanding of you grows over time through regular use.",
      "After each reply it picks the personal facts out of what you said, up to three, and keeps each one as a memory.",
      "To have something kept word for word, start your message with the word Remember and a colon. Remember: My friend Sally's kids are named Jacob and Samantha.",
      "A page called the Memory Manager lists every memory. Open it from System Controls.",
      "In the Memory Manager you can change a memory, delete one, or add your own.",
      "Search the list by a word, or choose a category. Check several memories to delete them together.",
      "Facts taken from the same message sit together, under the heading What you said. Tap the quote to read the whole message.",
      "Tap a memory to open its panel. The panel shows how it is linked to others: what it updates, what it contradicts, what it relates to.",
      "Passing things, like where you parked, stop being recalled after two weeks.",
      "They stay in the list, marked EXPIRED. A button on each one, Keep as a long-term memory, makes it lasting.",
      "When a new fact contradicts an old one, Zynkbot asks you which is right.",
      "The memory that was replaced is kept, marked REPLACED. A button on it, Undo replacement, brings it back.",
      "The Memory Manager has a section called About me. It builds a report of what Zynkbot knows about you.",
      "The report has a timeline, your categories and tags, and the people and places you have mentioned.",
      "Another section of the Memory Manager, Storage, is where backup is set up.",
      "A backup is optional, and it is paid: $3 a month. The Backup tour explains what it is and why it costs.",
      "Storage also has a Clear All button. It deletes every memory on this device, and it asks twice first.",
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
      "Each row in History has a pin. Tap it to keep that conversation at the top of the list. A row can also be deleted.",
      "Zynkbot opens to the conversation you were in last, on any of your devices, unless you closed it with New.",
      "Beside the title is a button called Mode. It changes how Zynkbot answers you.",
      "Tool mode does only what is asked, without commentary. Debate mode argues back.",
      "Editing mode only fixes what you dictate or type, for grammar and spelling. Translate mode puts it into another language.",
      "Premise mode takes what you state as true and reasons from it.",
      "In Tool, Premise, Editing and Translate modes, nothing is learned about you.",
      "Debate mode remembers what you debated, in your memories, so you can debate again later without starting over.",
      "To remove a debate completely, delete those memories, or all of them, in the Memory Manager.",
      "Say: save that as a document. The reply is kept as a file in the Zynkbot folder.",
      "Open a conversation in History. At its foot is a button, Export a sealed copy.",
      "It saves the conversation as a file that shows if anyone changes it later.",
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
      "Tap Start and say Hey Zynk twenty times, with the TV off. Wait for the count to move between each one.",
      "Keep the page open: nothing counts while it is closed. Take your time.",
      "Move around: facing the phone, facing away, from across the room. Vary how you say it: quick and slow, louder and softer.",
      "Teach each phone once. Every microphone sounds different, so a voice taught on another phone is not used here.",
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
      "When you stop talking you hear a second, shorter tone. Your words were taken.",
      "The answer is spoken aloud, and written into your conversation as well.",
      "It answers a question, or acts on a request, such as: remind me every month to check if that movie is streaming yet.",
      "Listening for Hey Zynk happens on the phone. Unless you choose otherwise, so does turning your speech into text. No sound leaves the phone.",
      "The Voice page has a switch called Start listening when the phone starts. With it on, Hey Zynk is ready again after a restart.",
      "The microphone button in the message box is for dictation: what you say becomes text in the box.",
      "Tap the microphone, speak, and tap it again. Left alone, it stops by itself.",
      "A setting on the Voice page, Dictation Engine, chooses how speech becomes text.",
      "It can be done on the device, or by OpenAI, which adds punctuation and needs a key.",
      "Another switch on the Voice page, Speak replies in the app, has the answers to typed messages read aloud too.",
      "The setting called Voice for reading aloud chooses which voice you hear.",
    ],
    related: ['voiceteach', 'timers', 'todo'],
  },
  timers: {
    title: 'Timers, alarms and the clock',
    screens: [
      "On the phone, Zynkbot has its own timer, alarm and stopwatch.",
      "Say or type: set a timer for ten minutes. Set an alarm for 7 30 AM. Start stopwatch.",
      "A timer rings with the screen off or the app closed, and says what it is. It rings for 30 seconds unless you stop it.",
      "Several can run at once. Each one shows above the message box.",
      "Ask what time it is, or what the date is. The app answers from its own clock, with no model.",
    ],
    related: ['voice', 'todo'],
  },
  model: {
    title: 'Models and keys',
    screens: [
      "A model is the part that writes the answers. You choose which one.",
      "With the model on this device, your messages go to no AI company.",
      "A cloud model is stronger on hard questions. What you ask it goes to the company that runs it.",
      "A cloud model needs a key from that company. You pay the company for what you use. You pay us nothing for it.",
      "To enter a key, open System Controls, then Current Model, then Keys and servers.",
      "The Current Model page is also where you choose which model answers, and where a model for this device is added.",
      "The Current Model line in System Controls always names the model in use.",
      "On the same page there is a line that says What will this cost? Tap it to see what you have used today and this month.",
      "Under Advanced there is a feature called Ensemble. It asks several models the same question and combines their answers.",
      "Ensemble keeps every run, so you can read it again later.",
    ],
    related: ['containment', 'web', 'start'],
  },
  web: {
    title: 'Searching the web',
    screens: [
      "When a question needs current information, Zynkbot says so and offers a search. Nothing is searched until you tap.",
      "The card shows the words it would search for. You can change them first.",
      "When you ask by voice, after Hey Zynk, the search runs without asking, because you cannot tap.",
      "With a cloud model, the search runs through that company, on your key.",
      "With the model on this device, it goes to DuckDuckGo, or to a search service you name under Keys and servers.",
      "Only the search words leave your device.",
      "Under the answer is a line called View sources. Tap it to see the pages that were used.",
      "Put a web address in your message, and Zynkbot reads that page and answers from it.",
    ],
    related: ['model', 'kb'],
  },
  containment: {
    title: 'Safety modes',
    screens: [
      "Zynkbot has a setting called Containment Mode. It decides what Zynkbot will and will not answer. You set it, not a company.",
      "There are five modes to choose from.",
      "Sovereign mode is where it starts: it warns you, and blocks nothing.",
      "Guardian mode blocks dangerous content.",
      "Child mode is the strictest and is meant for children. It needs an OpenAI key and the internet.",
      "Witness mode filters nothing at all.",
      "HIPAA mode is for health work. It stops a message that holds an identifier, such as a phone number, and keeps no conversation history.",
      "To change the mode, open System Controls, then Containment Mode.",
    ],
    related: ['model', 'start'],
  },
  sync: {
    title: 'ZynkSync',
    screens: [
      "ZynkSync gives your own devices one memory: your phone, your laptop, your computer.",
      "They talk to each other directly, over your own Wi-Fi. There is no cloud in between.",
      "To pair two devices, open System Controls and then ZynkSync on both.",
      "On one, press Generate Code. It shows an address and a code.",
      "On the other, type in that address and that code. You do this once for each pair.",
      "From then on, what you tell one device the others know. Conversations, kit lists and the food log travel too.",
      "The ZynkSync page has a Sync Now button, which starts a sync at once.",
      "Its Rename button gives this device the name that your other devices show.",
      "The Chat button sends a note, a password or a message from one of your devices to another.",
      "The Unsync button beside a device stops the syncing with it. Your memories stay where they are, on both devices.",
    ],
    related: ['link', 'backup', 'memory'],
  },
  link: {
    title: 'ZynkLink',
    screens: [
      "ZynkLink connects your Zynkbot with another person's, to pass files and to chat.",
      "It shares the files you choose. It does not share your memories.",
      "It is under System Controls, Advanced, ZynkLink.",
      "On one device press Generate Code. On the other press Link to Device, and type in the address and the code.",
      "The ZynkLink page shows a folder called Files from this device. It is your own. What you put there, your linked devices can see.",
      "Each linked device has a folder there too, called Files from and its name. Open it, and save what you want.",
      "To pick several files, press Select, or press and hold one on a phone.",
      "Then save them, send them to the Knowledge Base, or remove them.",
      "ZChat is a private chat between the two devices. Its messages are kept on those two devices and nowhere else.",
    ],
    related: ['sync', 'kb'],
  },
  backup: {
    title: 'Backup',
    screens: [
      "Zynkbot keeps your memories on your own devices. Nobody else holds a copy.",
      "So if your devices are lost or broken, your memories are gone with them.",
      "A backup is a second copy, kept somewhere safe, away from your devices.",
      "A backup is optional. You never have to use one. But without it, a lost device or an accident can take your memories for good.",
      "It holds your memories, your conversations and your keys.",
      "It is locked before it leaves this device, with a key only your devices hold. Whoever stores it cannot read it.",
      "Zynk Backup is our service for this. It keeps your locked copy on storage we rent from Cloudflare.",
      "Zynk Backup costs $3 a month, or $30 a year. That payment is how Zynkbot funds its further development.",
      "Zynk Backup opens with version 1.0. Until then its box is shown grayed.",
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
    title: 'Your documents',
    screens: [
      "The Knowledge Base lets Zynkbot answer from your own documents.",
      "To add documents, open System Controls, then Knowledge Base. On a phone, the Add files button brings them in from the phone's own files.",
      "It reads text, PDF and Word documents, web pages saved from a browser, and code.",
      "A document is indexed before Zynkbot can read it. That happens on your device and sends nothing anywhere.",
      "Then tap the KB button under the message box. It turns green, and your next question is answered from your documents.",
      "Tap it again and it stays on for every question. A third tap turns it off.",
      "If your documents do not hold the answer, Zynkbot says so and does not make one up.",
      "The page can sort the list, and find a document by its name.",
    ],
    related: ['link', 'conversations', 'web'],
  },
  kits: {
    title: 'Kits',
    screens: [
      "A kit gives the memory a job: a grocery list, a kitchen, a to-do list.",
      "Turn kits on under System Controls, Kits. To-do is on from the first day.",
      "A kit asks a few questions when it goes on. You can change the answers later from its row.",
      "The kits and snap-ins you have on are behind the Kits & snap-ins button, by the message box.",
      "Each one works by voice, by typing, or by hand in its own window.",
      "A paid kit is free for 7 days from the day you first turn it on. No card and no account.",
      "Turn a kit off and its buttons go. What it holds stays, unless you choose Forget everything from this kit.",
      "The Kits page shows, in full, what each kit tells Zynkbot.",
      "The Scanner kit reads a barcode with the camera and names the product. One tap puts it on the Grocery list or in the Kitchen.",
      "Diet is a snap-in, which is a bigger add-on than a kit. It is turned on the same way, under System Controls, Snap-ins.",
    ],
    related: ['grocery', 'kitchen', 'todo'],
  },
  grocery: {
    title: 'The grocery list',
    screens: [
      "The Grocery kit keeps your shopping list.",
      "Say or type: we're out of milk. Or: add bananas and dish soap.",
      "For two of something, say the number with it: add 2 cans of soup.",
      "If you still have some, say so: add peanut butter, I'm running low.",
      "Food that went bad counts as out. Say: the milk has spoiled. Milk goes on the list.",
      "When you have bought something, say: got the eggs. That checks eggs off.",
      "Ask: what's left on the list? It reads back what you still need.",
      "Tap Kits & snap-ins, then My list. A window shows what you need, by section of the store. You can type an item straight into it.",
      "In the store, check off each thing as it goes into your cart. Uncheck it to put it back.",
      "When you finish, tap Done shopping. With the Kitchen kit on, what you bought goes into your kitchen.",
    ],
    related: ['kitchen', 'todo', 'diet'],
  },
  kitchen: {
    title: 'The kitchen',
    screens: [
      "The Kitchen kit knows what food you have, and what you have cooked.",
      "When it goes on, check what you have in four lists: cupboard, fridge, freezer and spices.",
      "Tell it what you have: add marinara to my kitchen. Put six pounds of hamburger in the freezer.",
      "Tap Kits & snap-ins, then Kitchen. A window shows everything in your kitchen.",
      "Check a box in that window when you run out of something, and it goes on the Grocery list.",
      "Ask: what can I make? It answers from what is in your kitchen.",
      "A section of the Kitchen window called This week shows today and the next seven days.",
      "Its Plan my week button fills in seven dinners, starting with dishes you liked.",
      "After you cook, add the dish in the section called Meals you made. Its leftovers count as food for four days.",
      "Tap Leftovers under a dish to keep them longer, or to clear them.",
      "You can mark a dish Not again. It is then never put in a plan again.",
      "When Zynkbot gives you a recipe worth keeping, say: save that as a recipe.",
      "Saved recipes are kept in the Kitchen window, in the section called Recipes.",
      "The kit comes with one recipe, one-pan chicken and potatoes, to show how a saved recipe looks. You can remove it.",
    ],
    related: ['grocery', 'diet', 'kits'],
  },
  todo: {
    title: 'To-do and reminders',
    screens: [
      "The To-do list keeps your tasks, and reminds you of them.",
      "Say: remind me to call the dentist. It goes on the list at once.",
      "Give it a time, and the phone rings then: remind me to walk at 1 pm today. Or: remind me in 20 minutes.",
      "A task can come back: remind me to take my pills every day at 8 am.",
      "It understands every day, every Friday, every weekday, every other week, every month and every year.",
      "Or fill in a form. Open the To-do list and tap New reminder.",
      "The form sets the name, the day and time, how often it repeats, your notes, and what it says aloud.",
      "When it is done, check it off, or say so: I called the dentist.",
      "A finished task moves to a section of the list called Done. Put back returns it to the list. Clear done empties that section.",
      "To remove a task, say: take the water bill off my to-do list.",
      "A removed task is kept for a week, under Taken off the list, in case you want it back.",
    ],
    related: ['voice', 'timers', 'grocery'],
  },
  diet: {
    title: 'Diet',
    screens: [
      "Diet is a food log you keep by talking. It counts calories, carbs, protein and fat against goals you set.",
      "Turn it on under System Controls, Snap-ins. Give it your goals and your way of eating, or leave them empty.",
      "Say or type what you ate and how much: I had two eggs and three slices of bacon for breakfast.",
      "It answers with what it logged and your day so far. The numbers come from the USDA food table inside the app, not from the AI.",
      "Tap Kits & snap-ins, then Diet. The Food log opens: your day as bars against your goals. The arrows at the top show earlier days.",
      "Wrong? Say so: the chili was about 600 calories. Or tap the entry in the Food log.",
      "Tap an entry to open it. You can change the amount, the meal or the numbers, or remove it.",
      "If it logged the wrong food, the line Not the right food? in the entry lets you choose another.",
      "A sandwich, a chili or a soup is logged as a typical recipe and marked check this. Change it if yours is different.",
      "With a cloud model, a dish the table lacks is estimated by that model, and the entry says so. With the on-device model nothing is asked.",
      "For packaged food, check the box Look up packaged foods online. A brand is then looked up at Open Food Facts, a public database.",
      "It is off until you check it. A lookup sends the food's name or barcode number, and nothing else from your log.",
      "The Food log has a button, Scan a barcode. It reads a package with the phone's camera.",
      "The scanning is done by the Scanner kit, which comes with Diet and switches on with it.",
      "An entry has a button, Add to favorites. It keeps that food with its amount. After that, one tap logs it again.",
      "A section of the Food log called My foods lists what is kept for a food: your own numbers, or a product you picked.",
      "The Forget button beside one removes it.",
      "The Food log has a section called Progress. It shows thirty days against your goal.",
      "You can write your weight in Progress if you want to. Nothing asks for it.",
      "Progress can also save the whole log as a file on this device, for a spreadsheet. Nothing is sent.",
      "The log counts only what you eat yourself. It stays on your devices and syncs between them.",
    ],
    related: ['kitchen', 'grocery', 'kits'],
  },
};

export const tourTitle = (id) => TOURS[id]?.title || '';

/** Ask the app to play a tour, from anywhere: the app listens for this in one place. */
export function playTour(id) {
  if (!TOURS[id]) return;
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
    const t = setTimeout(() => setAt((n) => n + 1), screenMs(tour.screens[at]));
    return () => clearTimeout(t);
  }, [tour, at, playing, end]);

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
            {tour.screens[at]}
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
