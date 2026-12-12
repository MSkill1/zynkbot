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
      "Everything else is in System Controls. On a phone, tap Settings beside Send. On a computer, click the round gear.",
      "New starts a fresh conversation. History holds the old ones.",
      "Under each reply, Copy copies it and Save keeps it as a document in the Zynkbot folder.",
      "The paperclip attaches a picture or a file to your message. A picture needs a cloud model to read it.",
      "Quick asks a one-off question in its own window, outside your conversation. It can also fix a text you wrote, or translate one.",
      "Ask what time it is, or the date, and the app answers at once from its own clock.",
      "Kits give the memory a job: a to-do list, a grocery list, a kitchen. They are behind the Kits & snap-ins button, by the message box. The Kits tour explains them.",
      "Most pages have a Tour button. It plays a short tour of that page, like this one.",
    ],
    related: ['memory', 'kits', 'conversations', 'model'],
  },
  memory: {
    title: 'Memory',
    screens: [
      "Zynkbot remembers what you tell it about yourself, so you never have to say it twice.",
      "After each reply it picks the personal facts out of what you said, up to three, and keeps each one as a memory.",
      "To have something kept word for word, start your message with the word Remember and a colon. Remember: My friend Sally's kids are named Jacob and Samantha.",
      "The Memory Manager lists every memory. You can change one, delete one, or add your own.",
      "Search the list by a word, or choose a category. Check several memories to delete them together.",
      "Facts taken from one message sit together under What you said. Tap the quote to read the whole message.",
      "A memory's panel shows how it is linked to others: what it updates, what it contradicts, what it relates to.",
      "Passing things, like where you parked, leave recall after two weeks. They stay in the list marked EXPIRED, with a Keep button.",
      "When a new fact contradicts an old one, Zynkbot asks you which is right. A replaced memory is marked REPLACED, with Undo replacement.",
      "About me builds a report of what it knows about you: a timeline, your categories and tags, and the people and places.",
      "Storage is where backup is set up. Clear All, there, deletes every memory on this device. It asks twice first.",
      "Grocery items, tasks and the food log are not in this list. Each is in its own kit's window.",
    ],
    related: ['backup', 'sync', 'conversations'],
  },
  conversations: {
    title: 'Conversations',
    screens: [
      "Each conversation is kept. Sophro, the model on the device, titles the conversation with the topics talked about. The pencil renames it.",
      "New starts a fresh conversation thread. History lists them all by day, with older months closed until you open them.",
      "In History, type a word to find every conversation that holds it. A tap opens one at the match, with the word marked.",
      "The pin on a row keeps a conversation at the top of the list. A row can also be deleted.",
      "Zynkbot opens to the conversation you were in last, on any of your devices, unless you closed it with New.",
      "Mode, beside the title, changes how it answers. Tool does only what is asked, without commentary. Debate argues back.",
      "Editing only fixes what you dictate or type, for grammar and spelling. Translate puts it into another language.",
      "Premise takes what you state as true and reasons from it. In Tool, Premise, Editing and Translate, nothing is learned about you.",
      "Debate remembers what you debated, in your memories, so you can debate again later without starting over.",
      "To remove a debate completely, delete those memories, or all of them, in the Memory Manager.",
      "Say: save that as a document. The reply is kept as a file in the Zynkbot folder.",
      "At the foot of an opened conversation, Export a sealed copy saves it as a file that shows if anyone changes it later.",
    ],
    related: ['memory', 'kb', 'start'],
  },
  voice: {
    title: 'Hey Zynk and voice',
    screens: [
      "You can talk to Zynkbot without touching the phone.",
      "First it has to learn your voice. Until it has, Hey Zynk is ignored. It takes about two minutes, once on each phone.",
      "Turn it on: System Controls, then Voice, then switch on the wake word under Hey Zynk. The teaching window opens.",
      "Tap Start and say Hey Zynk twenty times, with the TV off. Vary how you say it: quick and slow, louder and softer.",
      "Wait for the green dot at the top of the screen. It shows the microphone is on and Zynkbot is listening.",
      "Say: Hey Zynk. The phone plays a chime. Then ask your question.",
      "When you stop talking you hear a second, shorter tone. Your words were taken.",
      "The answer is spoken aloud, and written into your conversation as well.",
      "It answers a question or a request. Words said to someone else in the room get no answer.",
      "If it hears the words but is not sure the voice is yours, a card asks: Was that you? Yes teaches it your voice.",
      "Listening for Hey Zynk happens on the phone. Unless you choose otherwise, so does turning your speech into text. No sound leaves the phone.",
      "Start listening when the phone starts, on the Voice page, keeps Hey Zynk ready after a restart.",
      "The microphone in the message box is dictation. Tap it, speak, tap again. Left alone, it stops by itself.",
      "Dictation Engine chooses how speech becomes text: on the device, or by OpenAI, which adds punctuation and needs a key.",
      "Speak replies in the app reads typed answers aloud too. Voice for reading aloud chooses the voice.",
    ],
    related: ['timers', 'todo', 'grocery'],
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
      "Keys go in under System Controls, Current Model, Keys and servers.",
      "The Current Model page is also where you choose which model answers, and where a model for this device is added.",
      "The Current Model line in System Controls always names the model in use.",
      "On the same page, What will this cost? shows what you have used today and this month.",
      "Ensemble, under Advanced, asks several models the same question and combines their answers. It keeps every run.",
    ],
    related: ['containment', 'web', 'start'],
  },
  web: {
    title: 'Searching the web',
    screens: [
      "When a question needs current information, Zynkbot says so and offers a search. Nothing is searched until you tap.",
      "The card shows the words it would search for. You can change them first.",
      "Hands-free, after Hey Zynk, the search runs without asking.",
      "With a cloud model, the search runs through that company, on your key.",
      "With the model on this device, it goes to DuckDuckGo, or to a search service you name under Keys and servers.",
      "Only the search words leave your device. View sources, under the answer, lists the pages that were used.",
      "Put a web address in your message, and Zynkbot reads that page and answers from it.",
    ],
    related: ['model', 'kb'],
  },
  containment: {
    title: 'Safety modes',
    screens: [
      "Containment Mode decides what Zynkbot will and will not answer. You set it, not a company.",
      "Sovereign is where it starts: it warns you, and blocks nothing.",
      "Guardian blocks dangerous content.",
      "Child is the strictest and is meant for children. It needs an OpenAI key and the internet.",
      "Witness filters nothing at all.",
      "HIPAA is for health work. It stops a message that holds an identifier, such as a phone number, and keeps no conversation history.",
      "Change it under System Controls, Containment Mode.",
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
      "Sync Now starts a sync at once. Rename gives this device the name the others show.",
      "The Chat button sends a note, a password or a message from one of your devices to another.",
      "Unsync stops it. Your memories stay where they are, on both devices.",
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
      "Files from this device is your own folder. What you put there, your linked devices can see.",
      "Each linked device then appears as Files from, with its name. You save from there what you want.",
      "Select, or a long press on a phone, checks several files. Save them, send them to the Knowledge Base, or remove them.",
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
      "It holds your memories, your conversations and your keys.",
      "It is locked before it leaves this device, with a key only your devices hold. Whoever stores it cannot read it.",
      "Open the Memory Manager and tap Backup. It walks you through the rest.",
      "Restore brings everything back, on this device or on a new one. Memories already here are kept.",
      "Your paired devices share the key among themselves. Save it somewhere safe as well, under Storage, Key.",
      "If every device is lost, that saved key is the only way to open the backup.",
      "When memories have changed since the last backup, Zynkbot reminds you once a week.",
    ],
    related: ['memory', 'sync'],
  },
  kb: {
    title: 'Your documents',
    screens: [
      "The Knowledge Base lets Zynkbot answer from your own documents.",
      "Add them under System Controls, Knowledge Base. On a phone, Add files brings them in from the phone's own files.",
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
      "Diet is a snap-in. It is turned on the same way, under Snap-ins.",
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
      "Food that went bad counts as out: the milk has spoiled puts milk on the list.",
      "Got the eggs checks one off. What's left on the list reads back what you still need.",
      "My list shows what you need by section of the store. You can type an item straight into it.",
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
      "The Kitchen button shows everything in it. Check a box when you run out, and that goes on the Grocery list.",
      "Ask: what can I make? It answers from what is in your kitchen.",
      "This week shows today and the next seven days. Plan my week fills in seven dinners, starting with dishes you liked.",
      "After you cook, add the dish under Meals you made. Its leftovers count as food for four days.",
      "Tap Leftovers under a dish to keep them longer, or to clear them. A dish marked Not again is never planned again.",
      "When Zynkbot gives you a recipe worth keeping, say: save that as a recipe. Recipes, in the Kitchen window, keeps them.",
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
      "Done tasks sit under Done, with Put back. Clear done empties it.",
      "Take the water bill off my to-do list removes a task. It is kept for a week under Taken off the list.",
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
      "The Diet button opens the Food log: your day as bars against your goals. The arrows at the top show earlier days.",
      "Wrong? Say so: the chili was about 600 calories. Or tap the entry in the Food log.",
      "In an entry you can change the amount, the meal or the numbers, choose another food with Not the right food, or remove it.",
      "A sandwich, a chili or a soup is logged as a typical recipe and marked check this. Change it if yours is different.",
      "With a cloud model, a dish the table lacks is estimated by that model, and the entry says so. With the on-device model nothing is asked.",
      "For packaged food, check the box Look up packaged foods online. A brand is then looked up at Open Food Facts, a public database.",
      "It is off until you check it. A lookup sends the food's name or barcode number, and nothing else from your log.",
      "Scan a barcode reads a package with the camera. The Scanner kit comes with Diet, and switches on with it.",
      "Add to favorites keeps a food with its amount. After that, one tap logs it again.",
      "My foods lists what is kept for a food: your own numbers, or a product you picked. Forget removes one.",
      "Progress shows thirty days against your goal. You can write your weight there if you want to. Nothing asks for it.",
      "Progress also saves the whole log as a file on this device, for a spreadsheet. Nothing is sent.",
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
