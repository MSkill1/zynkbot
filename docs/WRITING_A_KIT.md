# Writing a kit

A kit gives Zynkbot's memory one job: a grocery list, a kitchen that knows what is in it,
a food log. This page is for a developer who wants to write one. It describes the
mechanism as it is on the `v1` branch in December 2026, and says where its limits are.

A kit is **one JSON file**. It has no code of its own. The file says what the model is
told while the kit is on, where the kit's data lives, what the kit asks when it is first
switched on, and which buttons it puts above the message box.

## What you need to know first

- **Kits are built into the app.** The files live in `zynkbot_rust/src-tauri/kits/` and are
  compiled in. There is no folder a user can drop a kit into, and no kit store for other
  people's kits. A new kit reaches users through a pull request, or through your own build.
- **A kit cannot run code, open the network, or read files.** It can only shape what the
  model says and ask the app to keep list items. That is deliberate: a kit is safe to
  switch on because of what it cannot do.
- **The on-device model is small.** Zynkbot's own model is a 4B model on a phone. Every
  word of a kit's instructions is in its prompt on every message while the kit is on.
  Short instructions with one worked example do better than long ones, and three kits on
  at once is already a strain. Measure, do not guess (see "Measuring it" below).
- **The licence.** Zynkbot is source-available: free for personal and noncommercial use,
  with a commercial licence for commercial use (`LICENSE`, `COMMERCIAL_LICENSE.md`).
  Contributions come under the agreement in `CLA.md`.

## The file

The smallest useful kit, a reading list. This example is not shipped and has not been
measured on the bench; it shows the shape.

```json
{
  "id": "reading",
  "name": "Reading",
  "version": 1,
  "icon": "📖",
  "tagline": "A reading list you keep by saying what you want to read.",
  "intro": [
    "Say it: \"add Middlemarch to my reading list\", \"I finished the Dickens\".",
    "Ask \"what is on my reading list?\" and it reads it back."
  ],
  "how": [
    "A list of books kept in Zynkbot's memory. Say what you want to read and it goes on the list; say you finished one and it is ticked off.",
    "Everything stays on your devices."
  ],
  "namespace": "reading",
  "instructions": "The user keeps a reading list with Zynkbot. When they name a book they want to read, add it. When they say they finished or read one that is on the list, mark it done. When they say to take one off, remove it. When the list changes, the whole reply is one short sentence naming what changed, followed by the change lines described below, and nothing else. When they ask what is on the list, read it back in the fewest words. Never add a book they did not name.",
  "sections": ["fiction", "non-fiction", "other"],
  "actions": {
    "note": "The change lines, one per change, exactly in this form (they are how the list is updated; a reply without them changes nothing). Sections: fiction, non-fiction, other.",
    "examples": [
      "[kit:reading add | Middlemarch | fiction]",
      "[kit:reading done | Middlemarch]",
      "[kit:reading remove | Middlemarch]"
    ],
    "worked_example": "User: put Middlemarch and The Power Broker on my reading list\nReply:\nAdded Middlemarch and The Power Broker.\n[kit:reading add | Middlemarch | fiction]\n[kit:reading add | The Power Broker | non-fiction]"
  },
  "questions": [
    { "id": "taste", "text": "What do you like to read?" }
  ],
  "prompts": [
    { "label": "My reading list", "text": "What is on my reading list?" }
  ]
}
```

### Field by field

| Field | What it does |
|---|---|
| `id` | Lower-case, one word. Used in the action lines and the settings. Never change it after release. |
| `name`, `icon`, `tagline` | What the Kits page shows. |
| `version` | A number you raise when the file changes. |
| `intro` | What the person can say to it. Shown once when the kit is switched on, and behind "What you can say" after. |
| `how` | What the kit does and where its data lives, in plain words, behind "How it works". Write this for a person, not for a model. |
| `namespace` | Where the kit's memories live. "Forget everything from this kit" deletes this namespace on every device, so give each kit its own. |
| `instructions` | What the model is told while the kit is on. It is placed just before the person's message. Leave it empty for a kit that has a window and takes no part in the conversation. |
| `actions` | Optional. The change lines the model may write (next section). A kit without it can advise but cannot keep a list. |
| `sections` | Optional. The groups a list kit sorts its items into. A section the model invents is filed under "other". |
| `questions` | Asked when the kit is switched on. The answers are given to the model with the instructions. A question with `options` is a tick list; `label` is its short heading. |
| `prompts` | The ready-made buttons above the message box. One with `text` sends that text. One with `action` opens a window, and windows are part of the app (see "What a kit cannot do"). |
| `paid`, `price`, `includes`, `bonus` | For kits sold by ContainAI. Leave them out. |
| `kind`, `family` | `"kind": "snapin"` lists it on the Snap-ins page, with `"family"` set to `"personal"` or `"professional"`. Leave them out for a kit. |

## Action lines

A model cannot be trusted to keep a list in its head, and a small one cannot be trusted to
call a tool. So a kit asks for something simpler: at the end of its reply the model writes
one line per change, in a fixed form.

```
[kit:reading add | Middlemarch | fiction]
```

The app takes these lines off the reply before the person sees it, checks each one, and
carries it out. The line is the only thing that changes the list; the sentence above it is
only what the person reads.

A list kit understands three actions:

| Line | What the app does |
|---|---|
| `add \| item \| section \| quantity` | Adds the item, or marks it needed again. Section and quantity are optional. `need` means the same. |
| `bought \| item` | Marks it done. `got` and `done` mean the same. |
| `remove \| item` | Takes it off. The row is kept for a week so a wrong removal can be put back, and the app says what it removed. |

Each item is one memory row in the kit's namespace, with its state in the row's tags. So
the list syncs between the person's devices, is in their backup, and shows in the Memory
Manager like any other memory, with nothing extra written.

The Diet snap-in has its own actions (`log`, `change`, `remove`) written in Rust
(`diet.rs`). A kit that needs more than the three list actions needs code, and is no longer
only a file.

## Putting it in the app

1. Save the file as `zynkbot_rust/src-tauri/kits/<id>.json`.
2. Add it to `KIT_FILES` in `zynkbot_rust/src-tauri/src/kits.rs`.
3. Add its id to the list in the test `the_shipped_kits_parse` in the same file.
4. Run the tests: `cd zynkbot_rust/src-tauri && LD_LIBRARY_PATH=lib/vosk cargo test --lib kits`.
5. Build and run the app (`docs/LINUX_INSTALLATION_GUIDE.md`, `docs/WINDOWS_INSTALLATION_GUIDE.md`).
   The kit is under System Controls, Kits.

## Measuring it

Wording that reads well can still fail on a small model. The reply bench runs a set of
messages through the real prompt with the kit on, three times each, and checks the action
lines the model wrote.

- The cases are JSON files in `labs/reply_bench/` (`cases_grocery.json` is the one to copy).
  A case is a message, the kit, what is already on the list, and what the reply must do.
- Run it against the on-device model:

  ```
  cd zynkbot_rust/src-tauri
  REPLY_BENCH_MODEL=~/.local/share/zynkbot/models/user/Sophro-4B-memory-v1-Q4_0.gguf \
  REPLY_BENCH_SET=../../labs/reply_bench/cases_reading.json \
  REPLY_BENCH_VARIANTS=after REPLY_BENCH_RUNS=3 \
  LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib reply_bench -- --ignored --nocapture
  ```

  Leave out `--features cuda` on a machine with no NVIDIA card; it is slower. The header of
  `src/reply_bench.rs` has the options.
- Run it before and after every change to the wording. Removing words has helped more
  often than adding lines.
- Run the other kits' sets with yours switched on as well. A new kit's instructions can
  break an old kit's replies: with three kits on, "we're out of chicken" stopped
  producing a line until the app learned to catch that sentence itself.

## What a kit cannot do

- **Its own window.** The Grocery list, Kitchen, Food log and Scanner windows are React
  components in `zynkbot_rust/src/components/`, opened by a button's `action`. A new
  window is app code.
- **Anything outside the device.** No kit file can make a request. The Scanner kit and the
  Diet snap-in's lookup do, in Rust, behind a switch the person turns on, and their pages
  say exactly what is sent.
- **Be loaded at run time.** See the top of this page.

## Sending one in

Open an issue first and say what the kit is for and who would use it. A pull request
should carry the kit file, its bench cases, and the bench result on the on-device model.
`CONTRIBUTING.md` has the rest.
