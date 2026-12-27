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
  as the app holds a memory (the names are what the name finder finds in the fact; the vector
  is made one text at a time from title and fact, as the renewal, an edit and a restore make
  it, while a memory new from a conversation gets its vector from the fact alone: the second
  half counts both), and then takes each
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
- The second half (2026-12-26): `messages.txt` holds each of the 250 facts as Sam would say
  it in a message. `written_by_a_model`, a second ignored test in `memory_check.rs`, sends the
  messages through the app's own memory-making step with one model, into a store of that
  run's own, and then asks the same 94 questions. `written.py` counts what was written and
  what was handed.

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

**Corrected 2026-12-26** (Matt, 2026-12-23: "Yes, go ahead and fix the model call."). The
app runs the model with its inputs in their places (`EmbeddingModel::run_model`). A vector
made the earlier way cannot be compared with one made this way, so every stored vector now
says how it was made (`embedding_scheme`, migration 0034), and `memory::renew_vectors` makes
the others again: once on each device after the update, newest first, and again for a memory
that arrives by sync from a device on an older version or comes out of an older backup. Until
a memory's vector is renewed it is found by its names and tags. The Knowledge Base's
passages are renewed the same way, and the kits' routing vectors check themselves. The
numbers that scores are compared with were measured anew: the bar (below), the three numbers
that mark two texts as the same thing (0.93, 0.87 and 0.86: unchanged, `scale_bench`),
Ensemble mode's own bar (0.50 to 0.30) and the search of the built-in guides (no change
needed, `guide_bench`). `safety_classifier.rs` calls its model the same wrong way and is a
separate question. Test builds can still run the model the earlier way
(`MEMORY_CHECK_OLD_CALL=1`, or `local_embeddings::in_the_old_call` for one thread), which is
how the two ways are compared. The tables below were made on 2026-12-23, before the
correction, with the model run rightly by a switch. What the app would hand
the model with the inputs in their places, at several bars (`results/run_corrected_call.json`,
with corrections 2 to 4 below):

| bar                         | needed of 110 (cloud / computer / phone) | handed in all | off the subject    | for the 12 that need none |
|-----------------------------|------------------------------------------|---------------|--------------------|---------------------------|
| as the app runs the model   | 98 / 79 / 77                             | 2777 / 658 / 376 | 2218 / 352 / 158 | 339 / 84 / 48             |
| 0.35, the bar as it stands  | 87 / 79 / 75                             | 730 / 421 / 274  | 329 / 116 / 60   | 6 / 6 / 6                 |
| 0.30                        | 95 / 87 / 78                             | 1056 / 490 / 314 | 604 / 168 / 92   | 15 / 15 / 15              |
| 0.275                       | 96 / 87 / 78                             | 1310 / 516 / 323 | 829 / 187 / 98   | 21 / 21 / 21              |
| 0.25                        | 97 / 84 / 78                             | 1574 / 550 / 337 | 1071 / 219 / 110 | 39 / 36 / 28              |
| 0.22                        | 101 / 85 / 79                            | 1856 / 588 / 354 | 1313 / 252 / 125 | 66 / 55 / 39              |
| 0.20                        | 102 / 85 / 79                            | 2023 / 610 / 365 | 1459 / 271 / 134 | 100 / 65 / 43             |

Part of what a model on the device gains in these rows comes through links: when the bar
leaves fewer than its budget, linked memories take the free places, and the links here are
right because they were written by hand. `report.py bar` prints the rows for eleven bars.

The same bars on the private copy of a real database (`recall_bench::bar_bench`: 52
questions, 39 of them with expected memories, 79 expected memories; every memory embedded
again both ways, links left out):

| bar                       | expected of 79 (cloud / computer / phone) | handed for one question (cloud) |
|---------------------------|-------------------------------------------|---------------------------------|
| as the app runs the model | 71 / 59 / 53                              | 28.6                            |
| 0.35, the bar as it stands | 67 / 67 / 58                             | 9.3                             |
| 0.30                      | 69 / 68 / 59                              | 13.0                            |
| 0.275                     | 72 / 68 / 59                              | 15.4                            |
| 0.25                      | 72 / 68 / 59                              | 18.0                            |
| 0.20                      | 74 / 70 / 60                              | 24.8                            |

Both stores say the same: with the inputs in their places a model on the device is handed
more of what it needs at any of these bars, and a cloud model is handed about as much as
today with half the memories once the bar is lowered to about 0.275. Two rules that could
stand beside a bar were counted and are not supported. Leaving out what scores far under
the best one looked harmless on the made-up person (bar 0.30 and nothing more than 0.20
under the best: 91 needed memories at 5.1 memories for a question) and loses 17 of the 69
on the real copy. Never handing fewer than a handful when enough memories score a little
under the bar gains no more than a lower bar does. On the real copy a shared name alone
lets through less than one memory for a question, so the rule that a name match passes
whatever its score is not what fills the list.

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

**5. The line under a reply listed more than the model was handed.** It listed what the
search returned and what the links added; the model is handed the first 30, 7 or 4 of them.
With a cloud model up to 38 were listed and 30 handed; with the phone's own model up to 18
were listed and 4 handed. Over the 94 questions, 522, 505 and 787 memories were listed that
the model never read (a cloud model, a computer's own model, the phone's own model).
Corrected 2026-12-23 (Matt: "go ahead and implement only what was handed"): the line lists
the memories the model was handed (`commands::chat::listed_under_the_reply`), and this check
counts by the same function.

**6. A linked memory never reaches a model on the device.** Linked memories follow the whole
list, and the search alone already fills the 7 or 4 places. Not changed: whether places
should be kept for them depends on whether the links a model writes are right, which this
check does not measure.

## After corrections 2 to 5 (`results/run_2026-12-23.json`)

|                                                     | a cloud model | a computer's own model | the phone's own model |
|-----------------------------------------------------|---------------|------------------------|-----------------------|
| Needed memories handed, of 110                      | 95 to 98      | 77 to 79               | 75 to 77              |
| Questions with every needed memory handed, of 78    | 66 to 68      | 57 to 59               | 55 to 57              |
| Questions with none of their needed memories handed | 3 to 1        | 11 to 9                | 12 to 10              |
| Memories handed that are off the subject            | 2252 to 2218  | 377 to 352             | 173 to 158            |
| Handed though replaced, finished or run out         | 5 to 0        | 0                      | 0                     |
| Listed under the reply though run out               | 93 to 0       | 46 to 0                | 46 to 0               |
| Listed under the reply but not handed to the model  | 580 to 0      | 543 to 0               | 825 to 0              |
| Follow-ups: needed memories handed, of 6            | 4 to 6        | 3 to 5                 | 2 to 4                |

On the private copy of a real database the whole-word rule lost no expected memory in any row
of the cut measurement (`recall_bench::cut_bench`, 38 questions, 70 expected memories) and
left the 51 questions as they were (32 among the first four, 33 among the first ten).

## After the correction of the model call (`results/run.json`, 2026-12-26)

**The bar and the best eight.** With the model run rightly the bar alone cannot tell a short
question about the person from a message that needs nothing: "Where do I live these days?"
scores 0.18 to 0.26 against the memory that answers it, and "Good morning." scores 0.34
against its best unrelated memory. So the app keeps a bar of 0.275 (`memory::RECALL_BAR`)
and adds one rule: a message that says I, me, my, mine, myself, we, us, our or ours is handed
at least its eight best memories whatever they score (`memory::RECALL_AT_LEAST`). Every
other message keeps the bar alone. Counted on both stores before it was built: the bar of
0.275 alone hands a cloud model 96 of the 110 needed memories here and 72 of the 79 expected
ones on the private copy; with the rule, 99 and 75, at 15.5 and 16.4 memories for a message.
The rule of 2026-12-23 that was not supported is a different one (never fewer than a
handful for any message).

What the app's own code hands over now, against the table above:

|                                                     | a cloud model | a computer's own model | the phone's own model |
|-----------------------------------------------------|---------------|------------------------|-----------------------|
| Needed memories handed, of 110                      | 98 to 99      | 79 to 86               | 77 to 79              |
| Questions with every needed memory handed, of 78    | 68 to 71      | 59 to 63               | 57 to 59              |
| Questions with none of their needed memories handed | 1 to 2        | 9 to 4                 | 10 to 8               |
| Memories handed in all, over the 94 questions       | 2777 to 1453  | 658 to 586             | 376 to 346            |
| of them off the subject                             | 2218 to 939   | 352 to 241             | 158 to 114            |
| Handed for the 12 questions that need none          | 339 to 21     | 84 to 21               | 48 to 21              |

A cloud model is handed about 15 memories for a message where it was about 30. A model on
the device gains the most: its 7 or 4 places are no longer taken by unrelated memories. By
kind of question, needed memories handed (cloud / computer / phone): a shared name 12, 12, 12
of 12; other words 18, 18, 16 of 18; several needed 25, 16, 12 of 34; replaced 7, 6, 6 of 7;
look-alikes 13, 13, 13 of 13; passing facts 4, 4, 4 of 5; standing instructions 8, 6, 6 of 9;
long messages 6, 5, 5 of 6; follow-ups 6, 6, 5 of 6.

## The second half: memories that the models wrote (`results/written_*.json`, 2026-12-26)

Matt, 2026-12-26: "The rest of the memory test. It checks whether memories that Sophro and
the cloud models write are found again."

In the first half the 250 memories are written by hand. Here Sam tells the app the same 250
facts as 250 messages, one fact a message, in the order of the days he told them
(`messages.txt`), and the app's own memory-making step writes the memories with one model:
the call that lists the facts in a message, the app's checks on each fact, the check for a
repeat and for a contradiction, the storing (`written_by_a_model` in `memory_check.rs`).
Each model writes a store of its own. Then the 94 questions are asked of that store as the
model that wrote it would be asked: a cloud model is handed up to 30 memories, the phone's
own model 4. A needed memory counts as handed when at least one memory written from its
message is handed. `written.py` counts.

The models: Sophro, the phone's own model, run on a desktop from the file the phone holds;
`claude-sonnet-5`; `gpt-6.2-sol`; `grok-4.7`; `mistral-large-latest`. The text below was
written from the first three; the two others finished later the same day, stand in the
tables, and get a paragraph of their own at the end.

What each model wrote from the 250 messages:

|                                                                | Sophro-4B-memory-v1-Q4_0 | claude-sonnet-5 | gpt-6.2-sol | grok-4.7 | mistral-large-latest |
|----------------------------------------------------------------|--------------------------|-----------------|-------------|----------|----------------------|
| messages that became a memory, of 250                          | 209                      | 227             | 204         | 209      | 215                  |
| messages that became two memories or more                      | 0                        | 11              | 5           | 4        | 19                   |
| memories written                                               | 209                      | 238             | 209         | 214      | 236                  |
| no memory: the model listed nothing to keep                    | 37                       | 19              | 42          | 38       | 31                   |
| no memory: taken for a repeat of an earlier one                | 0                        | 0               | 0           | 0        | 0                    |
| no memory: the call failed three times                         | 0                        | 0               | 0           | 0        | 0                    |
| no memory: the app took the fact to point at something unnamed | 3                        | 3               | 3           | 2        | 3                    |
| no memory: a message of two words is not sent on               | 1                        | 1               | 1           | 1        | 1                    |
| no memory: another reason                                      | 0                        | 0               | 0           | 0        | 0                    |
| standing instructions kept, of 8                               | 4                        | 8               | 8           | 8        | 8                    |
| replaced facts marked as replaced, of 6                        | 5                        | 6               | 5           | 4        | 5                    |
| memories marked as replaced that were not                      | 0                        | 0               | 0           | 0        | 0                    |
| passing facts marked as passing, of 17                         | 13                       | 15              | 12          | 13       | 15                   |
| lasting facts marked as passing                                | 38                       | 46              | 23          | 37       | 33                   |
| of them run out by now                                         | 37                       | 44              | 21          | 35       | 31                   |
| cards raised                                                   | 16                       | 1               | 1           | 1        | 1                    |
| cards: the new fact did replace the old one                    | 5                        | 0               | 1           | 1        | 1                    |
| cards: the two do stand side by side                           | 0                        | 0               | 0           | 0        | 0                    |
| cards: no contradiction was there                              | 11                       | 1               | 0           | 0        | 0                    |
| model calls, at most                                           | 461                      | 490             | 461         | 465      | 488                  |
| minutes of writing                                             | 6                        | 23              | 36          | 92       | 133                  |

What the 94 questions were handed. The first two columns are the first half, the store
written by hand:

|                                                     | by hand, a cloud model | by hand, the phone's model | Sophro-4B-memory-v1-Q4_0 | claude-sonnet-5 | gpt-6.2-sol | grok-4.7 | mistral-large-latest |
|-----------------------------------------------------|------------------------|----------------------------|--------------------------|-----------------|-------------|----------|----------------------|
| needed memories handed, of 110                      | 99                     | 79                         | 58                       | 82              | 75          | 70       | 82                   |
| questions with every needed memory handed, of 78    | 71                     | 59                         | 38                       | 57              | 52          | 48       | 57                   |
| questions with none of their needed memories handed | 2                      | 8                          | 29                       | 13              | 17          | 22       | 13                   |
| memories handed in all, over the 94 questions       | 1453                   | 346                        | 329                      | 1500            | 1484        | 1467     | 1600                 |
| of them off the subject                             | 939                    | 114                        | 142                      | 1066            | 1086        | 1054     | 1148                 |
| handed for the 12 questions that need none          | 21                     | 21                         | 9                        | 25              | 26          | 33       | 40                   |
| not handed: never written                           | 0                      | 0                          | 20                       | 5               | 22          | 20       | 12                   |
| not handed: written and current, not found          | 11                     | 31                         | 20                       | 7               | 6           | 7        | 9                    |
| handed: an old fact that a newer one replaced       | 0                      | 0                          | 0                        | 0               | 0           | 12       | 0                    |
| handed: a passing fact whose time is over           | 0                      | 0                          | 0                        | 0               | 0           | 0        | 0                    |
| not handed: written, then ran out                   | 0                      | 0                          | 12                       | 16              | 7           | 13       | 7                    |

**The search finds a model's memories as well as the ones written by hand.** Of the needed
memories that were written and are current, a cloud model was not handed 7 of 89
(`claude-sonnet-5`) and 6 of 81 (`gpt-6.2-sol`), against 11 of 110 with the store written
by hand; Sophro at its four places 20 of 78, against 31 of 110. What is lost is lost in the
writing, in three ways.

**1. Lasting facts marked as passing.** Since 2026-10-26 the fact-listing call also says
whether a fact is "passing": over in days or weeks, such as an errand, where something is
parked, an appointment, a trip, how the person feels this week. A memory marked so leaves
recall two weeks later and stays in the Memory Manager under a gray label EXPIRED, with a
button "Keep as a long-term memory". The models put the mark on far more than that: Sophro
on 38 of Sam's lasting facts, `claude-sonnet-5` on 46, `gpt-6.2-sol` on 23, and 37, 44 and
21 of them had run out by the day of the questions. 9, 12 and 6 of those facts are ones a
question needs (12, 16 and 7 of the 110 places). All three models marked "I changed the
smoke detector batteries on November 1, 2026", "My mother fell in the dining room in August
2026 and bruised her hip, with no fracture" and "I paid Ruth back the $2,000 I owed her in
March 2026". `claude-sonnet-5` also marked "I got my flu shot at the pharmacy on October
10, 2026", "I'm building white oak kitchen cabinets for Mrs. Patel, 14 boxes with shaker
doors" and "My truck has 148,000 miles on it as of November 2026"; Sophro "My father Walt
died in March 2019", "I quit smoking in 2015 after twenty years" and "I graduated from
Dover High School in 1998". By the event day the model itself wrote down, 28, 22 and 6 of
the marked facts had already happened on the day of the run (counted in each run's own
database; the result files do not hold the event day). Of the 46 of `claude-sonnet-5`, by
the author's reading: 20 are things that happened, 15 are errands, plans, wishes and loose
ends (gutters to clean before the first snow, a gift still to buy, a lost jacket), 7 are
work in progress or a running count, 4 are plain facts or habits. `person.txt` calls a fact
lasting when a question asked later needs it, and a reader may fairly call some of the 15
passing. Of the 17 facts that `person.txt` itself calls passing, the models marked 13, 15
and 12.

**2. Messages that gave no memory.** The fact-listing call returned nothing for 37
(Sophro), 19 (`claude-sonnet-5`) and 42 (`gpt-6.2-sol`) of the 250 messages. Most of them
are among the 45 messages that say something about a person or a thing in Sam's life
without I, me, my or we ("Ruth lives in Dover with her husband Theo and their daughter
Ana.", "Mrs. Patel wants soft-close hinges and brushed brass pulls on her cabinets."): of
those 45, 16, 29 and 5 became a memory. Of the 205 messages that do say I, me, my or we,
the call returned nothing for 8, 3 and 2. The call is asked for the personal facts about
the person, and is told that a thing the person only mentions, that is not theirs, is no
fact about them. In the app the call also gets the two turns just before the message; here
no message has any, so nothing has said who Ruth is. How much better a real conversation
does is not measured. For 16 messages all three models returned nothing.
Sophro returned nothing for four of the eight standing instructions ("Call me Sam, never
Samuel.", "I don't want emoji in replies.").

**3. Two rules of the app's own.** Three whole facts (two with `grok-4.7`) were dropped by
the check that keeps out a fact that points at something unnamed
(`memory_checks::points_at_something`), because the sentence ends on "it", although it names
the thing: "Sam keeps his father's 1950s wood lathe in the shop and still uses it.", "Sam
likes spicy food and grows his own hot peppers for it.", "Sam sold his aluminum jon boat in
2024 because he never used it." The rule was corrected the same day (below). And a message
of two words ("I'm left-handed.") is not sent to the memory step
(`ConversationEngine::is_memory_worthy` wants three). That rule is deliberate and stays
(Matt, 2026-12-26: "the message of 2 words was deliberately decided as a way to cut down on
false positives at some point. There are a lot more sentence fragments than there are things
that should be considered for memories that are 2 words.").

**What held.** Both cloud models kept all eight standing instructions. Of the six facts that
a later message replaces, 5, 6 and 5 were marked as replaced, no memory was marked as
replaced wrongly, and no question was handed a replaced fact or a passing fact whose time
was over. The cloud models raised one card each (the question to the person whether two
memories contradict each other); Sophro raised 16, 11 of them for two facts that do not
contradict.

**The vector from the fact alone or from the title and the fact.** A memory new from a
conversation gets its vector from the fact alone; the renewal, an edit and a restore make
it from the title and the fact. The same three stores, asked both ways:

|                                                                                           | Sophro-4B-memory-v1-Q4_0 | claude-sonnet-5 | gpt-6.2-sol | grok-4.7 | mistral-large-latest |
|-------------------------------------------------------------------------------------------|--------------------------|-----------------|-------------|----------|----------------------|
| needed memories handed, of 110, vector from the fact alone, as the conversation stores it | 58                       | 82              | 75          | 70       | 82                   |
| memories handed in all, vector from the fact alone, as the conversation stores it         | 329                      | 1500            | 1484        | 1467     | 1600                 |
| needed memories handed, of 110, vector from the title and the fact                        | 56                       | 85              | 76          | 72       | 84                   |
| memories handed in all, vector from the title and the fact                                | 337                      | 1501            | 1448        | 1406     | 1546                 |

No difference that would carry a change, so the conversation's storing is left as it is.

**The two other companies' models.** `grok-4.7` and `mistral-large-latest` show the same
three losses. They marked 37 and 33 lasting facts as passing, of which 35 and 31 had run
out, and 13 and 7 of the 110 places were lost to that. The fact-listing call returned
nothing for 38 and 31 messages. Both kept all eight standing instructions and raised one
card. Of the needed memories, 70 and 82 were handed. `grok-4.7` marked 4 of the 6 replaced
facts, and its questions were handed a replaced fact 12 times; the others, none. The
writing took 92 and 133 minutes, most of it waiting between calls.

**Limits of this half.** One fact a message, no conversation before it, and one run for
each model; by how many memories a second run of the same model would differ is not
measured. The reply is not part of it: a cloud model's own word on whether a message holds
anything to keep (the MEMORY line of its reply) is not asked for, and every message goes to
the memory step. In the five runs of the morning all 250 messages were told on the day of
the run, so every date in a message was read against that day, while each memory then got
the day it was told as its date: "on December 12", read on 26 December, was a day already
past. The runs after the corrections tell each message on its own day. Another model of the
same company can differ from the one named.

### After the corrections of the same day (`results/after_*.json`)

Matt, 2026-12-26: "Go ahead and fix the passing mark." and, of the rule that dropped a fact
ending on "it", "go ahead and make that fix." Three things changed in the app, and one in
the check.

- **A fact about a day that has passed is never passing.** The model's word is refused when
  the day the fact is about lies before the day the message is told
  (`memory_extras::already_happened`). The day is the one the model itself gave. Where it
  gave none and the message names a year, a year before the current one counts as past.
- **The sentence that tells a model what passing means is narrower**
  (`memory_prompts::passing_rule`): true only for something still ahead or going on right
  now that will be over within days or weeks and is of no use after that; false for who the
  person is, what they own, the people in their life, habits, health, likes, their work and
  the jobs they are doing, plans and wishes with no day set, and anything that has already
  happened, however small.
- **Memories already marked are checked by the same rule, once** (migration 0035): the mark
  comes off a memory whose day had already passed when it was written, and it is found
  again.
- **The rule about a fact that points at something unnamed** keeps a sentence that ends on
  "it" or "them" when the sentence itself says what that is: a joining word (and, because,
  but, so, when ...) with a part in front of it that names something and holds no pointing
  word (`memory_checks::says_what_it_is`). "The user wants to try it." and "Sam's sister
  recommended it." are still dropped.
- **The check tells each message on its own day.** The runs above told all 250 messages on
  the day of the run, so "on December 12", read on 26 December, was a day already past.
  Now the app's clock stands at noon of the day `person.txt` gives for the message while
  that message is written (`memory_extras::TOLD_AT`, in tests only). The runs before and
  after therefore differ in this as well, and the refusal above could not be measured
  without it.

Before and after, each a whole run of the 250 messages:

|                                              | Sophro before | Sophro after | `claude-sonnet-5` before | after | `gpt-6.2-sol` before | after |
|----------------------------------------------|---------------|--------------|--------------------------|-------|----------------------|-------|
| lasting facts marked as passing              | 38            | 19           | 46                       | 10    | 23                   | 1     |
| of them run out by the day of the questions  | 37            | 15           | 44                       | 9     | 21                   | 1     |
| passing facts marked as passing, of 17       | 13            | 13           | 15                       | 16    | 12                   | 13    |
| not handed: written, then ran out, of 110    | 12            | 7            | 16                       | 4     | 7                    | 0     |
| needed memories handed, of 110               | 58            | 62           | 82                       | 95    | 75                   | 77    |
| questions with every needed memory, of 78    | 38            | 42           | 57                       | 68    | 52                   | 53    |
| dropped for pointing at something unnamed    | 3             | 0            | 3                        | 0     | 3                    | 0     |
| the model listed nothing to keep             | 37            | 33           | 19                       | 13    | 42                   | 40    |
| standing instructions kept, of 8             | 4             | 4            | 8                        | 7     | 8                    | 7     |
| model calls, at most                         | 461           | 466          | 490                      | 488   | 461                  | 464   |

With a cloud model the narrower sentence does nearly all of it: after it, the model itself
said "passing" for 11 lasting facts (`claude-sonnet-5`) and 1 (`gpt-6.2-sol`), and the
refusal took back 1 and 0. With Sophro both parts count. With the earlier sentence and the
refusal (`after_sophro_earlier_wording.json`) Sophro said "passing" for 41 lasting facts,
16 were refused and 25 kept the mark; with the narrower sentence it said so for 25, 6 were
refused and 19 kept it, and 62 needed memories were handed against 60. So the phone's
model gets the narrower sentence too. No fact that `person.txt` calls passing was refused
in any run. The ten lasting facts `claude-sonnet-5` still marks are errands, jobs and loose ends
with no day (gutters to clean before the first snow, a gift still to buy, a saw blade to
order, a quote sent and not yet answered, a lost jacket), and a reader may fairly call
most of them passing. One standing instruction fewer was kept by each
cloud model than in the morning; one run each, so whether that is the changed wording or
the difference between two runs is not known. Sophro's store was also handed a replaced
fact 3 times after, none before, for the same reason unknown.

Not changed: a day the model gives that lies ahead of the day of the message is still
taken for a made-up date and dropped (`memory_extras::validate_event_date`), so a passing
fact about a day more than two weeks ahead can run out before its day.

### Old marks judged again (`results/again_*.json`)

The corrections above change how a new memory is marked. A memory written before them keeps
its mark, and the one-time database step can only judge a memory that holds a day. So the
app asks the model in use once more about each memory that still carries the mark
(`passing_again.rs`; Matt, 2026-12-26: "Go ahead and judge the old memories again."): after
a message's memory job, one batch of marked memories goes to the model that wrote that
message's memories, 20 in a call to a cloud model and 5 to a model on the device, each with
the day it was told, and the model answers by the wording of today as of that day. The app
only takes a mark off. It runs until no marked memory is left and then never again on that
device.

Measured on the memories each model had written and marked in the morning's run, before
the corrections (`written_<model>.json`), each judged again by the same model:

| | Sophro | claude-sonnet-5 | gpt-6.2-sol |
|---|---|---|---|
| model calls | 11 | 4 | 2 |
| lasting facts that carried the mark, before | 38 | 46 | 23 |
| lasting facts that carry it after | 4 | 4 | 4 |
| passing facts that carried the mark, before (of 17) | 13 | 15 | 12 |
| passing facts that carry it after | 6 | 15 | 12 |

Both cloud models took the mark off nearly every lasting fact and off no passing fact.
Sophro took it off 34 of 38 lasting facts and also off 7 of the 13 passing facts it had
marked. A passing fact without the mark stays in recall, as every fact did before the mark
existed; a lasting fact with the mark is lost to recall. So the step runs with a model on
the device too.

### A person or a thing told inside a conversation (`results/turns_*.json`)

The 45 messages that say something about a person or a thing in Sam's life without I, me,
my or we mostly gave no memory when told alone. In the app the fact-listing call also gets
the two turns just before the message. `people_facts_in_a_conversation` sends each of the
45 messages to that call twice: once after two turns about the same person or thing
(`turns_before.txt`: "I talked to my sister Ruth on the phone last night." and the reply
to it), and once after two turns about something else (a question about a cast iron pan). 90 calls a
model, none failed.

| of the 45 messages, a fact was listed         | Sophro | `claude-sonnet-5` | `gpt-6.2-sol` |
|-----------------------------------------------|--------|-------------------|---------------|
| told alone (the whole run after the corrections) | 18  | 36                | 8             |
| after two turns about the same person or thing | 30    | 42                | 33            |
| after two turns about something else           | 18    | 36                | 6             |

Inside a conversation about the person or thing, most of these messages do become a
memory; after talk about something else they fare as they do alone. So the loss in the
tables above is larger than what a person meets who is in the middle of talking about
Ruth, and it is real for a fact dropped into a conversation about something else. In
the 180 calls of the two cloud models the turns added a fact that the message does not
hold once; Sophro's 90 were not read for that.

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
- In the first half the memories are written as a careful model would write them, and the
  links are right by construction. What each model makes of the same facts is the second
  half's subject, with limits of its own that are listed there.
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
    python3 ../../labs/memory_check/report.py bar        # what the model is handed at eleven bars

`MEMORY_CHECK_OLD_CALL=1 MEMORY_CHECK_OUT=run_old_call.json` in front of the cargo line runs
the embedding model the way the app ran it until 2026-12-26 and writes a second result file;
`MEMORY_CHECK_RUN=run_old_call.json` in front of `report.py` reads it. The result files of
2026-12-23 are kept: `run_before.json` (0.9.7-beta3), `run_2026-12-23.json` (after
corrections 2 to 5, the model still run the earlier way) and `run_corrected_call.json` (the
same code with the model run rightly and the bar still at 0.35). The test needs the small
models under `zynkbot_rust/src-tauri/models/system` and uses a database in memory. A run
takes about a minute and a half.

The second half, one model at a time. A cloud run makes about 480 model calls on the keys
of the desktop's own installation and stops before it would pass `MEMORY_WRITTEN_MAX_CALLS`;
the writing took 6 minutes with Sophro on a desktop's graphics card, 23 with
`claude-sonnet-5`, 36 with `gpt-6.2-sol`, 92 with `grok-4.7` and 133 with
`mistral-large-latest`. Each run keeps its data in a new folder of its
own under the temporary folder.

    MEMORY_WRITTEN_BACKEND=anthropic ANTHROPIC_MODEL=claude-sonnet-5 MEMORY_WRITTEN_MAX_CALLS=650 \
    MEMORY_WRITTEN_OUT=../../labs/memory_check/results/written_claude-sonnet-5.json \
    LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib written_by_a_model -- --ignored --nocapture
    python3 ../../labs/memory_check/written.py                 # the tables
    python3 ../../labs/memory_check/written.py misses FILE     # each needed memory that was not handed, and why
    python3 ../../labs/memory_check/written.py writing FILE    # each message that did not become one current memory

`MEMORY_WRITTEN_BACKEND` is anthropic, openai, xai, mistral or the path of a .gguf file.
`MEMORY_WRITTEN_FIRST=10` sends only the first ten messages, for a trial.

The 45 messages about a person or a thing, each sent twice with two turns in front of it
(90 model calls; `MEMORY_WRITTEN_MAX_CALLS` is the cap here too):

    MEMORY_WRITTEN_BACKEND=anthropic ANTHROPIC_MODEL=claude-sonnet-5 \
    MEMORY_WRITTEN_OUT=../../labs/memory_check/results/turns_claude-sonnet-5.json \
    LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib people_facts_in_a_conversation -- --ignored --nocapture

Old marks judged again, from a result file of the second half (4 model calls for the 61
marked memories of `written_claude-sonnet-5.json`; `MEMORY_AGAIN_MAX_CALLS` is the cap):

    MEMORY_AGAIN_FROM=../../labs/memory_check/results/written_claude-sonnet-5.json \
    MEMORY_WRITTEN_BACKEND=anthropic ANTHROPIC_MODEL=claude-sonnet-5 MEMORY_AGAIN_MAX_CALLS=4 \
    MEMORY_AGAIN_OUT=../../labs/memory_check/results/again_claude-sonnet-5.json \
    LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib old_marks_judged_again -- --ignored --nocapture

`MEMORY_PASSING_RULE_ON_DEVICE=old` in front of a run with a .gguf file gives the model on
the device the earlier sentence about passing facts, as `after_sophro_earlier_wording.json`
was made.

Two more ignored tests stand beside it. `scale_bench` embeds every text both ways and counts
which pairs of texts each of the three "same thing" numbers marks. `guide_bench` indexes the
built-in guides in a database of its own and records what the guide search hands over for 32
questions about Zynkbot; run it once as it is and once with `MEMORY_CHECK_OLD_CALL=1`.
