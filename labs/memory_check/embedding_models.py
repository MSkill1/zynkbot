#!/usr/bin/env python3
"""Would another embedding model of about the same size find the needed memories more often?

Meaning only: no names, no tags, no links, no budget. Each model embeds the made-up
person's memories ("title. fact", as the app does) and the questions, and the place of
each needed memory among the current memories is counted. Needs `fastembed`, which is
not a part of the app; one way to have it:

    python3 -m venv ~/memory_check_env
    ~/memory_check_env/bin/pip install fastembed
    ~/memory_check_env/bin/python embedding_models.py
"""
import pathlib
import sys

import numpy as np

HERE = pathlib.Path(__file__).parent
# name for fastembed, what is put in front of a question, what is put in front of a memory
MODELS = [
    ("sentence-transformers/all-MiniLM-L6-v2", "", ""),  # the app's model
    ("BAAI/bge-small-en-v1.5", "Represent this sentence for searching relevant passages: ", ""),
    ("snowflake/snowflake-arctic-embed-s", "Represent this sentence for searching relevant passages: ", ""),
    ("intfloat/multilingual-e5-small", "query: ", "passage: "),
    ("sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2", "", ""),
]
PLACES = (1, 4, 7, 10, 30)


def lines(name):
    for line in (HERE / name).read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            yield [f.strip() for f in line.split("|")]


def with_the_name(text, name="Sam"):
    put = {"I": name, "me": name, "myself": name, "my": f"{name}'s", "My": f"{name}'s", "mine": f"{name}'s",
           "I'm": f"{name} is", "I've": f"{name} has", "I'd": f"{name} would", "I'll": f"{name} will"}
    out = []
    for word in text.split(" "):
        core = word.strip("?.,!\"")
        out.append(word.replace(core, put[core], 1) if core in put else word)
    return " ".join(out)


def main():
    from fastembed import TextEmbedding
    known = {m["model"] for m in TextEmbedding.list_supported_models()}
    memories = []
    for f in lines("person.txt"):
        marks = f[8]
        current = not any(m in marks for m in ("replaced-by", "ran-out", "done"))
        title, fact = f[4], f[5]
        text = fact if fact.lower().startswith(title.lower()) else f"{title.rstrip('.')}. {fact}"
        memories.append((f[0], text, current))
    keys = [m[0] for m in memories]
    questions = [(f[0], f[1], f[2], [k.strip() for k in f[3].split(",") if k.strip()]) for f in lines("questions.txt")]
    needed = sum(len(q[3]) for q in questions)
    print(f"{len(memories)} memories, {len(questions)} questions, {needed} needed memories\n")
    head = "model".ljust(62) + "".join(f"first {p}".rjust(10) for p in PLACES)
    for variant, rewrite in (("the question as it was asked", False), ("the person's name in place of I and my", True)):
        print(variant)
        print(head)
        for name, q_prefix, m_prefix in MODELS:
            if name not in known:
                print(f"{name}: not offered by this fastembed")
                continue
            model = TextEmbedding(name)
            mv = np.array(list(model.embed([m_prefix + m[1] for m in memories])))
            qv = np.array(list(model.embed([q_prefix + (with_the_name(q[2]) if rewrite else q[2]) for q in questions])))
            mv /= np.linalg.norm(mv, axis=1, keepdims=True)
            qv /= np.linalg.norm(qv, axis=1, keepdims=True)
            sims = qv @ mv.T
            within = {p: 0 for p in PLACES}
            for qi, q in enumerate(questions):
                order = [i for i in np.argsort(-sims[qi]) if memories[i][2]]
                place = {keys[i]: n + 1 for n, i in enumerate(order)}
                for k in q[3]:
                    for p in PLACES:
                        within[p] += place[k] <= p
            print(name.ljust(62) + "".join(str(within[p]).rjust(10) for p in PLACES))
        print()


if __name__ == "__main__":
    sys.exit(main())
