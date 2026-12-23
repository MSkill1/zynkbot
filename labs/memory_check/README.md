# The memory check: are the memories handed to the model the right ones?

Built 2026-12-23. Matt that day: "Could we design a general purpose test of the memory system
to see if the memories recalled are appropriate or if not, and whether wrong memories are being
recalled?"

Nothing here is used by the app. The person and everything said about him are made up.

## What is run

- `person.txt`: Sam Rivers, a carpenter, as 250 memories written the way Zynkbot stores a fact
  it was told (a title, one sentence in the third person, the subject area it is filed under,
  tags, names). 232 are current, 10 are passing facts whose two weeks have run out, 6 were
  replaced by a later memory, 2 are finished tasks. 64 links join memories as the app would
  (related, contradicts, updates). There are look-alikes on purpose: two doctors, two
  kitchens, two families named Patel.
- `questions.txt`: 94 questions, each with the memories a right answer needs, written down
  before any run. 12 share a name with their memory, 18 say it in other words, 10 need
  several memories ("What do you know about my sister?"), 7 are about something that was
  later replaced, 12 have look-alikes, 7 are about passing facts, 6 need a standing
  instruction to come along, 4 are long dictated messages, 6 are follow-ups ("When is her
  birthday?"), and 12 need no memory at all ("What's the capital of Australia?").
  78 questions need a memory, 110 needed memories in all.
- `memory_check.rs`, an ignored test in the app's own test suite. It stores the 250 memories
  the way the memory-making step stores one (the names are what the name finder finds in the
  fact, the vector is made one text at a time from title and fact), and then takes each
  question through the steps of a reply, calling the app's own functions: the name finder,
  the vectors, the hints, `memory::search_text`, `memory::hybrid_search_multi`,
  `memory::the_persons_own`, `memory::linked_to`, and the budget
  (`ConversationEngine::within_budget`). It does this for a cloud model (the search returns
  up to 30, the model is handed up to 30), a computer's own model (10 and 7) and the phone's
  own model (10 and 4). No model writes an answer: the check ends at what the model would be
  handed.
- `report.py` counts. A handed memory is "needed" when the question lists it, "on the
  subject" when it is about the same person or thing, and "off the subject" otherwise. The
  result file also holds, for every question, every memory's score parts, so `report.py` can
  put the lists together again under another rule without a new run. Before it counts any
  other rule it checks that its own putting-together gives back the app's lists for all 282
  cases.
- `embedding_models.py` compares embedding models by meaning alone, outside the app.

## How the app did before the check (0.9.7-beta3, `results/run_before.json`)

|                                                          | a cloud model | a computer's own model | the phone's own model |
|----------------------------------------------------------|---------------|------------------------|-----------------------|
| Needed memories handed, of 110                           | 95            | 77                     | 75                    |
| Questions with every needed memory handed, of 78         | 66            | 57                     | 55                    |
| Questions with none of their needed memories handed      | 3             | 11                     | 12                    |
| Memories handed in all, over the 94 questions            | 2775          | 658                    | 376                   |
| of them off the subject                                  | 2252          | 377                    | 173                   |
| Handed for the 12 questions that need none               | 340           | 84                     | 48                    |
| Handed though replaced, finished or run out              | 5             | 0                      | 0                     |
| Listed under the reply but not handed to the model       | 580           | 543                    | 825                   |
| Listed under the reply though run out                    | 93            | 46                     | 46                    |
| Linked memories found / handed                           | 613 / 33      | 261 / 0                | 261 / 0               |

By kind of question, needed memories handed (cloud / computer / phone): a shared name 12, 12,
12 of 12; other words 17, 15, 15 of 18; several needed 24, 14, 13 of 34; replaced 7, 6, 6 of
7; look-alikes 13, 13, 13 of 13; passing facts 4, 3, 3 of 5; standing instructions 8, 6, 6 of
9; long messages 6, 5, 5 of 6; follow-ups 4, 3, 2 of 6.

A question about one fact finds it: the needed memory is first in the search's order for 51
of the 110, and among the first four for 75. The losses are where a small budget meets a
question that needs several memories, in standing instructions, and in follow-ups.

## What the check found

**1. The embedding model is run with two of its inputs in the wrong places.** The library's
call is `forward(input_ids, token_type_ids, attention_mask)`. `llm/local_embeddings.rs` has
called it as `forward(token_ids, attention_mask, None)` since the file was written
(2026-06-20): the attention mask stands where the token types belong, so every word piece is
read as "second sentence", which this model never met in training, and no attention mask is
given, so in a batch the padding is read as text. The name finder (`nlp_enhancer.rs`) calls
the same library the right way. The vectors still carry meaning, but they sit close together:
for a question that needs no memory, the memory that scores best scores 0.54 in the middle
case, where the model run with its inputs in their places gives 0.32.

| needed memories among the first places, by meaning alone | first 1 | first 4 | first 7 | first 10 | first 30 |
|----------------------------------------------------------|---------|---------|---------|----------|----------|
| as the app runs the model                                | 46      | 63      | 70      | 75       | 90       |
| with the inputs in their places, in the app's own code   | 53      | 79      | 88      | 91       | 100      |
| the same model run by a reference library (fastembed)    | 53      | 79      | 88      | 91       | 99       |

For the 16 questions that should bring nothing (the 12 general ones and 4 about something
that has run out), the bar of 0.35 lets through 13 to 161 of the 232 current memories as the
app runs the model, 46 in the middle case. With the inputs in their places it lets through
none in the middle case and 10 at most. That is why a cloud model is handed about 28 memories
for "Good morning."

The earlier recall measurement on a private copy of a real database (51 questions,
`recall_bench.rs`) shows the same direction: the expected memory is among the first four for
32 questions as the app runs the model and for 37 with the inputs in their places, and among
the first ten for 33 and 37.

This is **not corrected in the app**. Every stored vector on every device was made by the
call as it stands, and so were the numbers that scores are compared with. A correction needs:
a new embedding scheme (`memory::EMBEDDING_SCHEME`) so that each device computes its vectors
again once, a rule for vectors that arrive by sync or from a backup made by an older version,
the Knowledge Base's stored vectors and the kits' routing vectors made again, and the bar of
0.35, the near-copy check, the kits' routing scores and the Knowledge Base's bars measured
anew. `safety_classifier.rs` calls its model the same wrong way and is a separate question.
Test builds can run the model both ways (`MEMORY_CHECK_CORRECTED_CALL=1`,
`EmbeddingModel::run_model`), which is how the rows above were made. What the app would hand
the model with the inputs in their places, at several bars (`results/run_corrected_call.json`,
with corrections 2 to 4 below):

| bar                         | needed of 110 (cloud / computer / phone) | handed in all | off the subject    | for the 12 that need none |
|-----------------------------|------------------------------------------|---------------|--------------------|---------------------------|
| as the app runs the model   | 98 / 79 / 77                             | 2777 / 658 / 376 | 2218 / 352 / 158 | 339 / 84 / 48             |
| 0.35, the bar as it stands  | 87 / 79 / 75                             | 730 / 421 / 274  | 329 / 116 / 60   | 6 / 6 / 6                 |
| 0.30                        | 95 / 87 / 78                             | 1056 / 490 / 314 | 604 / 168 / 92   | 15 / 15 / 15              |
| 0.25                        | 97 / 84 / 78                             | 1574 / 550 / 337 | 1071 / 219 / 110 | 39 / 36 / 28              |
| 0.22                        | 101 / 85 / 79                            | 1856 / 588 / 354 | 1313 / 252 / 125 | 66 / 55 / 39              |
| 0.20                        | 102 / 85 / 79                            | 2023 / 610 / 365 | 1459 / 271 / 134 | 100 / 65 / 43             |

Part of what a model on the device gains in these rows comes through links: when the bar
leaves fewer than its budget, linked memories take the free places, and the links here are
right because they were written by hand.

**2. A name met a stored name as letters inside a word.** Of 297 meetings of a question's
name with a memory, 41 were of that kind: "dana" met "Ana", "hank" met "Thanksgiving", "mr"
met "Mrs", and "australia" met the "St" of a church's name, which put three church memories on
top of the question about its capital. Corrected 2026-12-23: whole words (`memory::names_meet`).

**3. A link brought back a memory that had run out.** The search leaves such a memory out;
`memory::linked_to` did not. Corrected 2026-12-23.

**4. A follow-up was searched by itself.** "When is her birthday?" names nobody. Corrected
2026-12-23 for the narrow case that was measured: a message of at most eight words that holds
no name and says he, she, it or they is searched together with the person's message before
it (`memory::search_text`). Wider rules lost more than they found (see the last table).

**5. The line under a reply lists more than the model was handed.** It lists what the search
returned and what the links added; the model is handed the first 30, 7 or 4 of them. With the
phone's own model four memories are handed and up to eighteen are listed. Not changed: it
changes what the person sees, and waits for a decision.

**6. A linked memory never reaches a model on the device.** Linked memories follow the whole
list, and the search alone already fills the 7 or 4 places. Not changed: whether places
should be kept for them depends on whether the links a model writes are right, which this
check does not measure.

## After corrections 2 to 4 (`results/run.json`)

|                                                     | a cloud model | a computer's own model | the phone's own model |
|-----------------------------------------------------|---------------|------------------------|-----------------------|
| Needed memories handed, of 110                      | 95 to 98      | 77 to 79               | 75 to 77              |
| Questions with every needed memory handed, of 78    | 66 to 68      | 57 to 59               | 55 to 57              |
| Questions with none of their needed memories handed | 3 to 1        | 11 to 9                | 12 to 10              |
| Memories handed that are off the subject            | 2252 to 2218  | 377 to 352             | 173 to 158            |
| Handed though replaced, finished or run out         | 5 to 0        | 0                      | 0                     |
| Listed under the reply though run out               | 93 to 0       | 46 to 0                | 46 to 0               |
| Follow-ups: needed memories handed, of 6            | 4 to 6        | 3 to 5                 | 2 to 4                |

On the private copy of a real database the whole-word rule lost no expected memory in any row
of the cut measurement (`recall_bench::cut_bench`, 38 questions, 70 expected memories) and
left the 51 questions as they were (32 among the first four, 33 among the first ten).

## Tried and not supported

Counted by `report.py` on the recorded score parts, or by `embedding_models.py`:

- **The person's name in place of "I" and "my"** when the meaning is compared ("What do I
  drive?" against "Sam drives a truck"): fewer needed memories, with the app's model and with
  three others.
- **Other weights between names and meaning:** none placed more needed memories among the
  first four than the app's own (75); leaving names out of the score placed 72.
- **Another embedding model of the same size:** `bge-small-en-v1.5` 77 and
  `snowflake-arctic-embed-s` 79 needed memories among the first four, against 79 for the
  app's model run with its inputs in their places. A multilingual model of that size
  (`paraphrase-multilingual-MiniLM-L12-v2`) found 71.
- **Cutting by score as the app runs the model today** ("nothing more than 0.25 under the
  best"): it halves what a cloud model is handed and loses 4 needed memories.
- **Every message searched together with the one before it:** 84 needed memories for a cloud
  model in place of 98. **Every message that says "it":** it loses a needed memory of "Where
  do I take my truck when it needs work?".

Counted, and waiting on things this check does not measure: places kept for linked memories
inside the budget (2 of 7 and 1 of 4 give 85 and 78 needed memories in place of 79 and 77,
with links that are right by construction); "my sister" also searching by her name, from a
list of who is who written by hand (99 in place of 98 for a cloud model); every standing
instruction handed with every message, beside the budget (99 in place of 98, at eight more
memories with every message).

## Limits

- One made-up person by one author, who also wrote the questions and said which memories they
  need. A second store by a second author would show how much of this carries over.
- The memories are written as a careful model would write them, and the links are right by
  construction. Whether each model writes titles, tags, names, links and "replaced" marks
  that well is not measured here; that needs the made-up person's messages run through the
  real memory-making step.
- Recall only. Whether the model then answers rightly from what it was handed is the reply
  bench's subject (`labs/reply_bench`).
- Kits, the Knowledge Base, the modes and the Quick window are not part of it.
- 250 memories. A store of several thousand has more look-alikes.

## How to run it again

    cd zynkbot_rust/src-tauri
    LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib memory_check -- --ignored
    python3 ../../labs/memory_check/report.py            # the tables
    python3 ../../labs/memory_check/report.py misses     # each needed memory that was not handed
    python3 ../../labs/memory_check/report.py places     # places in the search's order, and the bar

`MEMORY_CHECK_CORRECTED_CALL=1 MEMORY_CHECK_OUT=run_corrected_call.json` in front of the cargo
line runs the embedding model with its inputs in their places and writes a second result
file; `MEMORY_CHECK_RUN=run_corrected_call.json` in front of `report.py` reads it. The test
needs the small models under `zynkbot_rust/src-tauri/models/system` and uses a database in
memory. A run takes about a minute and a half.
