#!/usr/bin/env python3
"""The second half of the memory check: are the memories a model writes found again?

Reads the result files of `written_by_a_model` (zynkbot_rust/src-tauri/src/memory_check.rs),
one for each model that wrote the made-up person's 250 messages into a store of its own,
and counts what was written and what the 94 questions were then handed.

    python3 written.py                      the files in results/ named written_*.json
    python3 written.py a.json b.json        these files
    python3 written.py misses FILE          every needed memory that was not handed, and why
    python3 written.py writing FILE         every message that did not become one current memory

A needed memory counts as handed when at least one memory written from its message is
handed. Each store is asked as the model that wrote it would be: a cloud model is handed
up to 30 memories, the phone's own model 4. The first column is the first half of the
check (`results/run.json`): the same person written by hand, in the form the app stores.
"""
import json, os, sys
from collections import Counter

HERE = os.path.dirname(os.path.abspath(__file__))


def person():
    """key -> the marks of person.txt."""
    out = {}
    for line in open(os.path.join(HERE, "person.txt"), encoding="utf-8"):
        if not line.strip() or line.startswith("#"):
            continue
        f = [x.strip() for x in line.split("|")]
        marks = [m.strip() for m in f[8].split(",") if m.strip()]
        out[f[0]] = {"marks": [m.split("=")[0] for m in marks], "replaced_by": [m.split("=")[1] for m in marks if m.startswith("replaced-by=")],
                     "subjects": [s.strip() for s in f[1].split(",") if s.strip()], "told_on": f[3]}
    return out


PERSON = person()
PASSING = {k for k, p in PERSON.items() if "until" in p["marks"] or "ran-out" in p["marks"]}
REPLACED = {k for k, p in PERSON.items() if p["replaced_by"]}
STANDING = {k for k, p in PERSON.items() if "standing" in p["subjects"]}


def own_kind(run):
    return "phone" if run["backend"] == "a model on the device" else "cloud"


def writing(run):
    """What the model made of the 250 messages."""
    mem = {m["id"]: m for m in run["memories"]}
    by_key = {}
    for m in run["memories"]:
        by_key.setdefault(m["key"], []).append(m)
    c = Counter()
    c["messages"] = len(run["messages"])
    for msg in run["messages"]:
        rows = by_key.get(msg["key"], [])
        c["messages that became a memory"] += bool(rows)
        c["messages that became two memories or more"] += len(rows) > 1
        if not rows:
            why = msg.get("why") or []
            if msg["outcome"] == "call 2 listed nothing":
                c["no memory: the model listed nothing to keep"] += 1
            elif msg["outcome"] == "call 2 failed":
                c["no memory: the call failed three times"] += 1
            elif why and all(w == "duplicate" for w in why):
                c["no memory: taken for a repeat of an earlier one"] += 1
            elif why and all(w == "points_elsewhere" for w in why):
                c["no memory: the app took the fact to point at something unnamed"] += 1
            elif msg["outcome"] == "never sent to the memory step":
                c["no memory: a message of two words is not sent on"] += 1
            else:
                c["no memory: another reason"] += 1
        for card in msg.get("cards") or []:
            c["cards raised"] += 1
            c["cards: " + {"keep_new": "the new fact did replace the old one", "keep_both": "the two do stand side by side",
                           "not_a_contradiction": "no contradiction was there"}[card["answer"]]] += 1
    c["memories written"] = len(run["memories"])
    for key in REPLACED:
        rows = by_key.get(key, [])
        c["replaced facts marked as replaced"] += bool(rows) and all(m["state"] == "replaced" for m in rows)
    c["memories marked as replaced that were not"] = sum(1 for m in run["memories"] if m["state"] == "replaced" and m["key"] not in REPLACED and "done" not in PERSON[m["key"]]["marks"])
    for key in PASSING:
        rows = by_key.get(key, [])
        c["passing facts marked as passing"] += bool(rows) and all(m["marked_passing_by_the_model"] for m in rows)
    c["lasting facts marked as passing"] = len({m["key"] for m in run["memories"] if m["marked_passing_by_the_model"] and m["key"] not in PASSING})
    c["of them run out by now"] = len({m["key"] for m in run["memories"] if m["marked_passing_by_the_model"] and m["key"] not in PASSING and m["state"] == "ran out"})
    c["standing instructions kept"] = sum(1 for k in STANDING if by_key.get(k))
    return c


def asking(run, which="asked", kind=None):
    """What the questions were handed, of the store as the model wrote it."""
    kind = kind or own_kind(run)
    mem = {m["id"]: m for m in run["memories"]}
    by_key = {}
    for m in run["memories"]:
        by_key.setdefault(m["key"], []).append(m)
    c = Counter()
    misses = []
    for q in run[which]:
        handed = q[kind]["handed"]
        keys = {mem[i]["key"] for i in handed}
        c["handed"] += len(handed)
        if q["kind"] == "none":
            c["handed for questions that need none"] += len(handed)
        got = 0
        for need in q["needs"]:
            c["needed"] += 1
            if need in keys:
                got += 1
                continue
            rows = by_key.get(need, [])
            if not rows:
                why = "never written"
            elif not any(m["state"] == "current" for m in rows):
                why = "written, then " + " and ".join(sorted({m["state"] for m in rows}))
            else:
                why = "written and current, not found"
            c["not handed: " + why] += 1
            misses.append((q["id"], q["kind"], need, why))
        c["needed handed"] += got
        if q["needs"]:
            c["questions that need a memory"] += 1
            c["questions with every needed memory handed"] += got == len(q["needs"])
            c["questions with none of theirs handed"] += got == 0
        for i in handed:
            m = mem[i]
            c["handed: an old fact that a newer one replaced"] += m["key"] in REPLACED
            c["handed: a passing fact whose time is over"] += "ran-out" in PERSON[m["key"]]["marks"]
            if m["key"] not in q["needs"] and not (set(m["subjects"]) & set(q["subjects"])):
                c["handed: off the subject"] += 1
    c["questions"] = len(run[which])
    return c, misses


def first_half():
    """The same counts for the person written by hand (results/run.json)."""
    path = os.path.join(HERE, "results", "run.json")
    if not os.path.exists(path):
        return None
    run = json.load(open(path))
    mem = {m["id"]: m for m in run["memories"]}
    out = {}
    for kind in ("cloud", "phone"):
        c = Counter()
        for q in run["questions"]:
            handed = q[kind]["handed"]
            c["handed"] += len(handed)
            got = sum(1 for n in q["needs"] if n in handed)
            c["needed"] += len(q["needs"])
            c["needed handed"] += got
            for n in q["needs"]:
                if n not in handed:
                    state = mem[n]["state"]
                    c["not handed: written and current, not found" if state == "current" else "not handed: written, then " + state] += 1
            if q["kind"] == "none":
                c["handed for questions that need none"] += len(handed)
            if q["needs"]:
                c["questions that need a memory"] += 1
                c["questions with every needed memory handed"] += got == len(q["needs"])
                c["questions with none of theirs handed"] += got == 0
            for i in handed:
                c["handed: an old fact that a newer one replaced"] += mem[i]["key"] in REPLACED
                c["handed: a passing fact whose time is over"] += "ran-out" in PERSON[mem[i]["key"]]["marks"]
                if i not in q["needs"] and not (set(mem[i]["subjects"]) & set(q["subjects"])):
                    c["handed: off the subject"] += 1
        c["questions"] = len(run["questions"])
        out[kind] = c
    return out


def table(rows, head):
    widths = [max(len(str(r[i])) for r in [head] + rows) for i in range(len(head))]
    line = lambda r: "| " + " | ".join(str(x).ljust(w) for x, w in zip(r, widths)) + " |"
    print(line(head)); print("|" + "|".join("-" * (w + 2) for w in widths) + "|")
    for r in rows:
        print(line(r))
    print()


def name_of(run):
    return run["model"]


def main():
    args = sys.argv[1:]
    if args and args[0] in ("misses", "writing"):
        run = json.load(open(args[1]))
        if args[0] == "misses":
            for which in ("asked", "asked_title_and_fact"):
                c, misses = asking(run, which)
                print(f"{which}: {c['needed handed']} of {c['needed']} needed memories handed")
                for qid, kind, need, why in misses:
                    print(f"  {qid:5} {kind:9} {need:22} {why}")
        else:
            by_key = {}
            for m in run["memories"]:
                by_key.setdefault(m["key"], []).append(m)
            for msg in run["messages"]:
                rows = by_key.get(msg["key"], [])
                if len(rows) == 1 and rows[0]["state"] == "current" and not msg.get("cards"):
                    continue
                print(f"{msg['key']:22} {msg['outcome']:24} why={msg.get('why')} cards={[(c['about'], c['answer']) for c in msg.get('cards') or []]}")
                for m in rows:
                    print(f"      -> {m['state']:9} passing={m['marked_passing_by_the_model']!s:5} {m['title']!r}: {m['fact']}")
        return

    files = args or sorted(os.path.join(HERE, "results", f) for f in os.listdir(os.path.join(HERE, "results")) if f.startswith("written_") and f.endswith(".json"))
    runs = [json.load(open(f)) for f in files]
    if not args:
        runs.sort(key=lambda r: (own_kind(r) != "phone", r["model"]))
    if not runs:
        print("no result files"); return

    print("## What each model wrote from the 250 messages\n")
    w = [writing(r) for r in runs]
    names = ["messages that became a memory", "messages that became two memories or more", "memories written",
             "no memory: the model listed nothing to keep", "no memory: taken for a repeat of an earlier one", "no memory: the call failed three times",
             "no memory: the app took the fact to point at something unnamed", "no memory: a message of two words is not sent on", "no memory: another reason",
             "standing instructions kept", "replaced facts marked as replaced", "memories marked as replaced that were not",
             "passing facts marked as passing", "lasting facts marked as passing", "of them run out by now",
             "cards raised", "cards: the new fact did replace the old one", "cards: the two do stand side by side", "cards: no contradiction was there"]
    of = {"messages that became a memory": 250, "standing instructions kept": len(STANDING), "replaced facts marked as replaced": len(REPLACED), "passing facts marked as passing": len(PASSING)}
    rows = [[n + (f", of {of[n]}" if n in of else "")] + [c[n] for c in w] for n in names]
    rows.append(["model calls, at most"] + [r["model_calls_at_most"] for r in runs])
    rows.append(["minutes of writing"] + [round(r["seconds_writing"] / 60) for r in runs])
    table(rows, [""] + [name_of(r) for r in runs])

    print("## What the 94 questions were handed, each store asked as the model that wrote it\n")
    base = first_half()
    cols, head = [], [""]
    if base:
        cols += [base["cloud"], base["phone"]]
        head += ["by hand, a cloud model", "by hand, the phone's model"]
    for r in runs:
        cols.append(asking(r)[0]); head.append(name_of(r))
    names = ["needed handed", "questions with every needed memory handed", "questions with none of theirs handed", "handed", "handed: off the subject",
             "handed for questions that need none", "not handed: never written", "not handed: written and current, not found",
             "handed: an old fact that a newer one replaced", "handed: a passing fact whose time is over"]
    label = {"handed for questions that need none": "handed for the 12 questions that need none", "needed handed": "needed memories handed, of 110", "questions with every needed memory handed": "questions with every needed memory handed, of 78",
             "questions with none of theirs handed": "questions with none of their needed memories handed", "handed": "memories handed in all, over the 94 questions",
             "handed: off the subject": "of them off the subject"}
    rows = [[label.get(n, n)] + [c[n] for c in cols] for n in names]
    gone = sorted({k for c in cols for k in c if k.startswith("not handed: written, then")})
    rows += [[n] + [c[n] for c in cols] for n in gone]
    table(rows, head)

    print("## The same stores with each vector made from the title and the fact\n")
    rows = []
    for which, said in (("asked", "from the fact alone, as the conversation stores it"), ("asked_title_and_fact", "from the title and the fact")):
        cs = [asking(r, which)[0] for r in runs]
        rows.append([f"needed memories handed, of 110, vector {said}"] + [c["needed handed"] for c in cs])
        rows.append([f"memories handed in all, vector {said}"] + [c["handed"] for c in cs])
    table(rows, [""] + [name_of(r) for r in runs])


if __name__ == "__main__":
    main()
