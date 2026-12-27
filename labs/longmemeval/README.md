# LongMemEval through Zynkbot's own memory code

LongMemEval (Wu et al., ICLR 2025, MIT license) is a public set of 500 questions about what
a chat assistant remembers of a made-up user. Each question comes with that user's earlier
conversations with an assistant, each with its date, and with the right answer.

- The benchmark: https://github.com/xiaowu0162/LongMemEval
- The data: https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned

The data is not in this repository. The test is `longmem_bench.rs` in the app's own test
suite, an ignored test, so it runs only when asked for. It uses the app's code as it stands:
nothing in the app is changed for the benchmark.

## What the test does with one question

1. The made-up user's messages go to the app's memory-making step one by one, in the order
   of their dates, each as of the moment it was sent. What the assistant of the data
   answered is never made into a memory, because Zynkbot makes memories of the person's own
   messages only.
2. A card the app raises ("these two contradict each other") is answered "keep both".
3. The question is asked as the first message of a new conversation: the app's search, the
   linked memories, the budget, the prompt and one call to the model. The clock in the
   prompt is set to the question's own date.
4. A second model judges the reply against the right answer with LongMemEval's own judging
   texts, yes or no.

## The first run, 2026-12-27

A sample of 98 questions from the benchmark's short file (`longmemeval_oracle.json`, which
holds only the conversations a question needs: about 2 conversations and 11 user messages a
question). The sample keeps the share of each kind of question. The model that wrote the
memories and answered was `claude-sonnet-5`; the judge was `gpt-6.2-sol`. One run.

| Kind of question | Right |
|---|---|
| A fact that changed later (knowledge-update) | 14 of 15 |
| A fact spread over several conversations (multi-session) | 20 of 26 |
| Dates and time spans (temporal-reasoning) | 21 of 26 |
| A fact from one conversation (single-session-user) | 12 of 14 |
| A preference (single-session-preference) | 6 of 6 |
| What the assistant itself said (single-session-assistant) | 3 of 11 |
| **All** | **76 of 98** |

The five questions of the sample whose right answer is "that was never said" were all
answered right. The run made at most 2,707 model calls: 1,058 user messages went through the
memory-making step and 1,398 memories were written.

**What the misses were.**
- The 11 questions about what the assistant said cannot be answered from memories of the
  person's own messages. Without them the count is 73 of 87.
- Of the other 14 misses, in 9 every memory written from the needed messages reached the
  model. Read one by one, about half of the 14 had lost a detail when the memory was written
  (the name of a store, a date), and the others were date arithmetic or counting things
  across conversations.

## What this does and does not show

- The short file tests the writing of memories and the answering more than the search: a
  question's whole history is a few conversations. The benchmark's long file gives each
  question about 48 conversations, and published scores are for that file and for all 500
  questions. This run cannot be set beside them.
- Two outside references from the benchmark's paper (arXiv 2410.10813, section 3.4), both
  from 2024. GPT-4o reading the needed conversations directly, with no memory system in
  between, scored 0.870 on the short file. In the paper's pilot, 97 questions with
  histories of 3 to 6 conversations were put to two commercial assistants with a memory
  feature, judged by people: ChatGPT with GPT-4o scored 0.5773 and Coze with GPT-4o 0.3299,
  against 0.9184 for GPT-4o reading the same histories directly. Zynkbot's 76 of 98 is
  0.78, with a newer model, another judge and another sample of questions, so these are
  reference points and not a ranking. A sample of 98 moves by several points from run to run.
- The judge is not the paper's model. Cards were answered "keep both" by the test, a choice
  a person would make case by case.

## Running it

Put the two data files in a folder outside the repository. From `zynkbot_rust/src-tauri`:

    LONGMEM_FILE=/path/to/longmemeval_oracle.json \
    LONGMEM_IDS=/path/to/ids.json \
    LONGMEM_BACKEND=anthropic LONGMEM_JUDGE=openai \
    LONGMEM_OUT=/path/to/result.json LONGMEM_MAX_CALLS=1750 \
    cargo test --lib -- --ignored --exact longmem_bench::longmemeval --nocapture

`LONGMEM_IDS` is a JSON list of question ids; without it every question of the file is run.
A run that is started again goes on after the questions the result file already holds, and
it stops before making more model calls than `LONGMEM_MAX_CALLS`. The calls are made with
your own keys: on the short file a question takes about 28 calls and 80 seconds. The long
file would take about 300,000 calls for all 500 questions and has not been run.
