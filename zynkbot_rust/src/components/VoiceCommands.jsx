import React, { useState } from 'react';
import Icon from './Icon';
import ControlsPage from './ControlsPage';

const sectionHeadingStyle = { color: '#8be9fd', fontSize: '0.85rem', fontWeight: '600', textTransform: 'uppercase', letterSpacing: '0.05em', margin: '16px 0 8px' };

// The Voice Commands page (rewritten 2026-12-07, Matt: "We have now expanded voice commands
// and how you use Zynkbot for all of the kits and everything far beyond what it was. We need
// to come up with a detailed explanation"). Plain words, one phrase per row; the kit groups
// say they apply only when that kit is on. Keep it in step with docs/ANDROID_USER_GUIDE.md.
export const COMMAND_SECTIONS = [
  {
    title: 'Two ways to talk',
    intro: 'Everything below works both ways: spoken after "Hey Zynk", or dictated with the mic button under the message box. Typing it works too.',
    items: [
      { cmd: '"Hey Zynk"', desc: 'Say it, wait for the chime, then ask. One question per wake: Zynkbot answers, then goes back to waiting for "Hey Zynk". It never listens on its own. If nothing is said within six seconds it closes with a short tone.' },
      { cmd: 'The mic button', desc: 'Tap it, talk, and the words appear in the message box. It stops by itself after a minute of silence, so a pause to think does not cut you off. Tap Send, or Enter.' },
      { cmd: 'Tap the Z', desc: 'Woke it by accident? Tapping the green Z cancels listening, or stops a reply being read, without sending anything.' },
      { cmd: '"Stop"', desc: 'Typed or dictated in the app, it stops a spoken reply. Hands-free the microphone is off while Zynkbot speaks, so tap the Z or the Stop button instead.' },
      { cmd: 'Numbers', desc: 'Say them as words or digits: "ten minutes", "10 minutes", "2 Powerade zero", "half a cup".' },
    ],
  },
  {
    title: 'Done by the app itself, instantly',
    intro: 'These never go to a model. They are the same every time and work offline.',
    items: [
      { cmd: '"Set a timer for 10 minutes"', desc: 'Zynkbot\'s own timer: it rings and says what it is with the phone asleep or the app closed. Seconds, minutes or hours; as many as you like. "Stop timer" cancels; with several, say "cancel the 10 minute timer". "Check timer" says what is left.' },
      { cmd: '"Set an alarm for 7:30 AM"', desc: '"Wake me up at 7 15" and "alarm at 6" work too. Without AM or PM it is the next one to come. "Cancel alarm", "cancel the 7 30 alarm", "check alarms".' },
      { cmd: '"Start stopwatch"', desc: '"Stop stopwatch" keeps the time, "start stopwatch" continues it, "reset stopwatch" clears it, "check stopwatch" says it.' },
      { cmd: 'When it rings', desc: 'Tap the orange Stop above the message box, or Stop on the notification. "Hey Zynk" cannot be heard over the ring. Left alone it stops after 30 seconds.' },
      { cmd: '"Remember: the gate code is 4471"', desc: 'The word remember, a colon, then the fact: saved in exactly those words, no rewording. Dictation often hears the colon as "colin" or "cohen"; those are accepted. "Remember this, the gate code is 4471" does the same with no colon.' },
      { cmd: '"What\'s the weather tomorrow?"', desc: 'Answered from Open-Meteo, no model and no key. Name a place ("weather in Boston") or it uses the town you have told it you live in.' },
      { cmd: '"Save that as a document called Outreach plan"', desc: 'The last reply becomes a file in the Zynkbot folder. "Make a list of three launch sites and save it as a document called sites" does both in one go.' },
    ],
  },
  {
    title: 'Your to-do list',
    intro: 'On from the first day. These are command phrases: the app carries them out itself, with no model call.',
    items: [
      { cmd: '"Remind me to renew my passport"', desc: 'Goes on the list at once. "Add call the dentist to my to-do list" and "don\'t let me forget to call the dentist" do the same.' },
      { cmd: '"Remind me to walk at 1 pm"', desc: 'A task with a time rings at that time, like an alarm, with a Stop button, over the lock screen too, on every device you have paired. "Tomorrow at 9", "on Friday at noon" and "in 20 minutes" work. A day with no clock time sets no reminder.' },
      { cmd: '"Remind me every Friday at nine to write the blog post"', desc: 'A task that comes back. It rings every Friday at nine on every device you have paired; check it off and it returns to the list at its next time. "Every day at 8 am", "every weekday at 7:30" and "every Monday and Thursday at 6 pm" work. "Every other Friday at nine" and "on the 1st of every month at nine" work too. Several times a day does not: the task goes on the list with no reminder, and Zynkbot says so.' },
      { cmd: '"Call my mechanic at 3, can you set an alarm?"', desc: 'A task asked for as an alarm or timer is the same thing: the task goes on the list and the reminder is set. "I need to call the vet at 4 pm, set me an alarm" too.' },
      { cmd: 'When a task is done', desc: 'Check it off in the To-do list. The ✕ beside a task takes it off; "Taken off the list" keeps it for a week in case that was a mistake.' },
      { cmd: '"What\'s on my to-do list?"', desc: 'Read back by the app from the list itself, in the fewest words.' },
      { cmd: 'Things to buy', desc: '"Remind me to buy bread" goes on the Grocery list, not the to-do list, when that kit is on.' },
    ],
  },
  {
    title: 'Grocery kit',
    intro: 'When the Grocery kit is on. The list is grouped by the part of the store, and it is the same on every device you have paired.',
    items: [
      { cmd: '"Add milk to the grocery list"', desc: 'Milk goes on the list. This is a command phrase: it starts with "add" and ends with "to the grocery list". "Add bananas and dish soap to the grocery list" works the same. Zynkbot answers with one line: "Added milk to your grocery list."' },
      { cmd: '"Add 2 Powerade zero to the grocery list"', desc: 'Say the number with the item and the list shows "Powerade zero ×2". "A dozen eggs" and "2 pounds of chicken" keep the amount in words.' },
      { cmd: 'In the store', desc: 'Open the list and check off each thing as it goes in your cart. The ✕ beside a thing takes it off the list, and "Put back" under "Taken off the list" undoes that.' },
      { cmd: '"What\'s on my grocery list?"', desc: 'Read back by the app from the list itself. What you bought before, and when, is in the list\'s window under "Bought before".' },
      { cmd: 'Any other sentence', desc: 'Changes nothing on the list. "We\'re out of milk" is an ordinary message; name the list to add to it.' },
    ],
  },
  {
    title: 'Kitchen kit',
    intro: 'When the Kitchen kit is on. It knows what is in your kitchen from the checklists you gave it and from what you bought lately. Most of the Kitchen is done in its window: the lists, the freezer counts, your meals and your recipes. For three meals you can make, tap the green button called What can I make tonight? at the foot of the Kitchen window.',
    items: [
      { cmd: 'Out of something', desc: 'Check its box in the Kitchen window. It counts as out and goes on the Grocery list. In the freezer, tap − when one comes out.' },
      { cmd: 'After you cook', desc: 'Add the dish under Meals you made in the Kitchen window. A note you saved with a recipe, such as "less paprika", is the recipe\'s last line under Recipes.' },
      { cmd: '"Make that keto" / "for two"', desc: 'Give it a recipe and ask for it changed: keto, vegetarian, fewer people.' },
    ],
  },
  {
    title: 'Diet snap-in',
    intro: 'When the Diet snap-in is on. Food is logged in the Food log window, not in the conversation. The app does the arithmetic from the food table inside it.',
    items: [
      { cmd: 'In the Food log: "2 eggs, 1 cup hash browns"', desc: 'Type or dictate what you ate in the box that reads What did you eat? Each food is logged with its amount. Without an amount a usual serving is counted. With a cloud model chosen, a whole sentence works there too: "I had two eggs and a cup of hash browns for breakfast".' },
      { cmd: 'A wrong entry', desc: 'Tap the entry in the Food log to change the amount, pick another food, type the numbers from the package, or remove it.' },
      { cmd: 'The day so far', desc: 'The Food log shows the day against your goals. Zynkbot never comments on your weight.' },
    ],
  },
  {
    title: 'Scanner kit',
    intro: 'When the Scanner kit is on. The camera is a tap, not a voice command.',
    items: [
      { cmd: 'Scan a package', desc: 'Tap Scan under the message box, point the phone at the barcode, and the product is shown. "Add to the Grocery list" puts it on the list. On a computer, type the number under the barcode.' },
    ],
  },
  {
    title: 'How Zynkbot decides who answers',
    intro: '',
    items: [
      { cmd: 'The app first', desc: 'Timers, alarms, the weather, "Remember:", the to-do and grocery command phrases above and a saved document are read by the app and never reach a model.' },
      { cmd: 'Everything else', desc: 'Every other message is an ordinary message to the model, and no kit acts on it. For anything the commands above do not cover, use the kit\'s own window.' },
      { cmd: 'A question changes nothing', desc: '"What\'s on my grocery list?" and "What\'s on my to-do list?" read the list; they never change it.' },
      { cmd: 'If it ignores you', desc: 'A command above that is not carried out: tell us the exact words.' },
    ],
  },
];

export function VoiceCommandsModal({ onClose, only }) {
  // Each group folds (Matt, 2026-12-07: "that list is going to grow quickly"). The first two
  // start open; a kit's group opens on a tap. Opened from a kit's own window (`only`, the
  // group's title), the page shows that group alone, open, with a button to the rest.
  const one = COMMAND_SECTIONS.find((s) => s.title === only);
  const [all, setAll] = useState(!one);
  const [open, setOpen] = useState(one ? { [one.title]: true } : { [COMMAND_SECTIONS[0].title]: true, [COMMAND_SECTIONS[1].title]: true });
  const toggle = (t) => setOpen((o) => ({ ...o, [t]: !o[t] }));
  const shown = all ? COMMAND_SECTIONS : [one];
  return (
    <ControlsPage icon="📋" title="Voice Commands" accent="#8be9fd" zIndex={2500} closeLabel="Close" onClose={onClose}
      introKey={all ? 'Voice Commands' : null}
      intro={all ? <>What you can say, and what happens to it. Everything here works spoken after "Hey Zynk", dictated with the mic button, or typed. Tap a group to open it.</> : null}>
      {shown.map((section) => (
        <div key={section.title} style={{ marginBottom: '6px' }}>
          <button type="button" aria-expanded={!!open[section.title]} onClick={() => toggle(section.title)}
            style={{ display: 'flex', alignItems: 'center', gap: '8px', width: '100%', background: '#343746', border: 'none', borderRadius: '8px', padding: '12px 10px', marginTop: '8px', cursor: 'pointer', textAlign: 'left' }}>
            <span aria-hidden="true" style={{ color: '#8be9fd', width: '14px', flexShrink: 0 }}>{open[section.title] ? '▾' : '▸'}</span>
            <span style={{ ...sectionHeadingStyle, margin: 0 }}>{section.title}</span>
            <span style={{ color: '#6272a4', fontSize: '0.78rem', marginLeft: 'auto' }}>{section.items.length}</span>
          </button>
          {open[section.title] && section.intro && <div style={{ color: '#9aa5c4', fontSize: '0.82rem', margin: '8px 0 10px' }}>{section.intro}</div>}
          {open[section.title] && section.items.map(({ cmd, desc }) => (
            <div key={cmd} style={{ marginBottom: '12px' }}>
              <div style={{
                fontFamily: 'monospace',
                fontSize: '0.88rem',
                color: '#50fa7b',
                background: '#1e1f29',
                border: '1px solid #44475a',
                borderRadius: '5px',
                padding: '5px 10px',
                display: 'inline-block',
                marginBottom: '3px',
              }}>
                {cmd}
              </div>
              <div style={{ color: '#9aa5c4', fontSize: '0.82rem', paddingLeft: '2px' }}>{desc}</div>
            </div>
          ))}
        </div>
      ))}
      {!all && (
        <button type="button" onClick={() => setAll(true)}
          style={{ marginTop: '14px', width: '100%', background: 'none', border: '1px solid #44475a', borderRadius: '8px', color: '#8be9fd', padding: '11px 12px', fontSize: '0.9rem', cursor: 'pointer', minHeight: '44px' }}>
          Show all voice commands
        </button>
      )}
    </ControlsPage>
  );
}

/**
 * The way to a kit's voice commands from the kit's own window (Matt, 2026-12-09: "in each
 * snap-in and kit, we should have a button to access the voice commands for that snap-in or
 * kit"). `section` is the group's title in COMMAND_SECTIONS. It says what it is in words: a
 * symbol alone told a new person nothing (the KB button, 2026-12-08).
 */
export function KitVoiceButton({ section }) {
  const [show, setShow] = useState(false);
  if (!COMMAND_SECTIONS.some((s) => s.title === section)) return null;
  return (
    <>
      <button type="button" onClick={() => setShow(true)} title="What you can say to this kit"
        style={{ display: 'inline-flex', alignItems: 'center', gap: '7px', background: 'none', border: '1px solid #44475a', borderRadius: '8px', color: '#8be9fd', padding: '8px 12px', fontSize: '0.85rem', cursor: 'pointer', minHeight: '40px', margin: '0 0 12px' }}>
        <Icon name="mic" /> Voice commands
      </button>
      {show && <VoiceCommandsModal only={section} onClose={() => setShow(false)} />}
    </>
  );
}
