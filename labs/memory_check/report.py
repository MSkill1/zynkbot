#!/usr/bin/env python3
"""Counts for the memory check.

Reads results/run.json, which the Rust test `memory_check` writes, and prints what the
model would be handed for the 94 questions: as the app does it today, and under other
rules tried here without a new run (see RULES).

    python3 report.py            the tables
    python3 report.py misses     every question with a needed memory that was not handed
    python3 report.py wrong      every handed memory that is off the subject, by question
    python3 report.py places     where the needed memories stand in the search's order, and how
                                 many memories pass the bar for a question that needs none
    python3 report.py bar        the bar moved from 0.15 to 0.50: what the model would be handed at
                                 each height, and the same with a second rule that leaves out what
                                 scores far under the best

MEMORY_CHECK_RUN names another result file in results/ than run.json:

    run_before.json                  the app as it stood until 2026-12-23 (0.9.7-beta3)
    run_corrected_call.json          the code of 2026-12-23 with the embedding model run with
                                     its inputs in their places, the bar still at 0.35
    run_before_corrected_call.json   the same on the code as it stood until 2026-12-23
    run_2026-12-23.json              the code of 2026-12-23 as the app then ran the model
"""
import collections
import json
import os
import pathlib
import statistics
import sys

HERE = pathlib.Path(__file__).parent
# key in run.json, how it is called, how many the search returns, how many the model is handed
MODELS = [("cloud", "a cloud model", 30, 30), ("computer", "a computer's own model", 10, 7), ("phone", "the phone's own model", 10, 4)]
MAX_LINKED = 8  # MAX_HOP_MEMORIES in memory::linked_to
BAR = 0.35      # the bar until 2026-12-26; a run made since names its own (memory::RECALL_BAR, "app_rules")


def load():
    run = json.loads((HERE / "results" / os.environ.get("MEMORY_CHECK_RUN", "run.json")).read_text(encoding="utf-8"))
    mem = {m["id"]: m for m in run["memories"]}
    # The rules of the code the run was made with. A run from before 2026-12-23 has no entry:
    # names met as pieces of words, and a link brought back a memory that had run out.
    made_with = run.get("app_rules", {})
    APP["names"] = made_with.get("names", "pieces")
    APP["links_skip_run_out"] = made_with.get("links_skip_run_out", False)
    APP["shown"] = made_with.get("shown", "all")
    APP["bar"] = made_with.get("bar", BAR)
    APP["at_least"] = made_with.get("at_least", 0)
    return run, mem


def kind_of(q, mid, mem):
    if mid in q["needs"]:
        return "needed"
    if set(mem[mid]["subjects"]) & set(q["subjects"]):
        return "on the subject"
    return "off the subject"


def as_the_app(q, model, run, mem):
    """What the Rust test recorded: the app's own code, step by step."""
    return q[model[0]]


def count(run, mem, pick):
    """pick(q, model, run, mem) -> {"found": [...], "linked": [...], "shown": [...], "handed": [...]}"""
    out = {}
    for model in MODELS:
        s = collections.Counter()
        by_kind = collections.defaultdict(collections.Counter)
        for q in run["questions"]:
            r = pick(q, model, run, mem)
            handed, shown, linked = r["handed"], r["shown"], set(r["linked"])
            k = by_kind[q["kind"]]
            k["questions"] += 1
            s["questions"] += 1
            if q["needs"]:
                got = len(set(q["needs"]) & set(handed))
                s["questions that need a memory"] += 1
                s["needed memories"] += len(q["needs"])
                s["needed memories handed"] += got
                s["questions with every needed memory handed"] += got == len(q["needs"])
                s["questions with no needed memory handed"] += got == 0
                k["needed"] += len(q["needs"])
                k["needed handed"] += got
                k["complete"] += got == len(q["needs"])
            s["handed"] += len(handed)
            k["handed"] += len(handed)
            for mid in handed:
                what = kind_of(q, mid, mem)
                s["handed: " + what] += 1
                k["handed: " + what] += 1
                if mem[mid]["state"] != "current":
                    s["handed though " + mem[mid]["state"]] += 1
                    s["handed though no longer current"] += 1
                if mid in linked:
                    s["linked memories handed"] += 1
                    s["linked handed: " + what] += 1
            s["questions where a linked memory was handed"] += any(m in linked for m in handed)
            for mid in shown:
                if mem[mid]["state"] != "current":
                    s["shown though no longer current"] += 1
            s["linked memories shown"] += len(linked)
            s["shown"] += len(shown)
            s["questions where more is shown than handed"] += len(shown) > len(handed)
            s["shown but not handed"] += len(set(shown) - set(handed))
            if q["kind"] == "none":
                s["questions that need none"] += 1
                s["handed for questions that need none"] += len(handed)
                s["questions that need none and got some"] += bool(handed)
        out[model[0]] = (s, by_kind)
    return out


def table(rows, head):
    widths = [max(len(str(r[i])) for r in [head] + rows) for i in range(len(head))]
    line = lambda r: "| " + " | ".join(str(c).ljust(w) for c, w in zip(r, widths)) + " |"
    return "\n".join([line(head), "|" + "|".join("-" * (w + 2) for w in widths) + "|"] + [line(r) for r in rows])


def share(a, b):
    return f"{a} of {b}" + (f" ({100 * a / b:.0f}%)" if b else "")


def summary(c, title):
    rows = []
    def row(label, f):
        rows.append([label] + [f(c[m[0]][0]) for m in MODELS])
    row("Questions that need a memory, every needed one handed", lambda s: share(s["questions with every needed memory handed"], s["questions that need a memory"]))
    row("Questions that need a memory, none of them handed", lambda s: share(s["questions with no needed memory handed"], s["questions that need a memory"]))
    row("Needed memories handed", lambda s: share(s["needed memories handed"], s["needed memories"]))
    row("Memories handed in all", lambda s: s["handed"])
    row("  of them needed", lambda s: share(s["handed: needed"], s["handed"]))
    row("  of them on the subject", lambda s: share(s["handed: on the subject"], s["handed"]))
    row("  of them off the subject", lambda s: share(s["handed: off the subject"], s["handed"]))
    row("Handed though replaced, finished or run out", lambda s: s["handed though no longer current"])
    row("Questions that need none: memories handed", lambda s: f'{s["handed for questions that need none"]} on {s["questions that need none and got some"]} of {s["questions that need none"]}')
    row("Questions where the line under the reply lists more than was handed", lambda s: share(s["questions where more is shown than handed"], s["questions"]))
    row("  listed there but not handed, in all", lambda s: s["shown but not handed"])
    row("  listed there though run out", lambda s: s["shown though no longer current"])
    row("Linked memories: found by a link / handed", lambda s: f'{s["linked memories shown"]} / {s["linked memories handed"]}')
    return f"### {title}\n\n" + table(rows, ["", *[m[1] for m in MODELS]])


def kinds(c, title):
    order = ["name", "plain", "many", "updated", "alike", "dated", "standing", "long", "follow", "none"]
    rows = []
    for k in order:
        r = [k, c["cloud"][1][k]["questions"]]
        for m in MODELS:
            b = c[m[0]][1][k]
            r.append(f'{b["needed handed"]} of {b["needed"]}' if b["needed"] else "-")
            r.append(f'{b["handed: off the subject"]} of {b["handed"]}')
        rows.append(r)
    head = ["kind", "questions"]
    for m in MODELS:
        head += [f"needed handed ({m[0]})", f"off the subject ({m[0]})"]
    return f"### {title}\n\n" + table(rows, head)


# ----------------------------------------------------------------------------------------
# Other rules, tried on the recorded score parts without a new run.
# ----------------------------------------------------------------------------------------
# run.json holds, for every question, every memory's parts: how close its meaning is to
# the question, the share of the question's names it holds, whether it is filed under a
# namespace the question points at, and the share of the question's words among its tags.
# as_ruled() puts them together again under a rule set. With APP it gives back the app's
# own lists; main() checks that before any other rule is counted.

APP = {
    "names": "pieces",       # how a question's name meets a stored name: "pieces" (one inside the other, the app), "whole" (whole words), "whole-no-titles"
    "name_floor": True,      # a memory with a name match comes back whatever its score
    "bar": BAR,              # the score a memory without a name match must reach
    "at_least": 0,           # a message that says I, me, my, we ... is handed this many of its best memories whatever they score (memory::RECALL_AT_LEAST)
    "name_weight": None,     # None: the app's 0.6 names + 0.4 meaning; a number: meaning + number x names
    "within": None,          # leave out what scores more than this below the best
    "links": "after",        # "after": linked memories follow the whole list (the app); a number: that many places are kept for them inside the budget; "none"
    "links_skip_run_out": False,
    "shown": "all",          # the line under the reply lists found and linked ("all", the app) or what was handed ("handed")
    "joined": False,         # the message is searched together with the one before it: False (the app), "always", or "points-back" (only a message that names nobody and says he, she, it, they ...)
    "named": False,          # the person's name stands in for "I" and "my" when the meaning is compared
    "who": False,            # "my sister" also searches by the sister's name, taken from WHO below
    "always": 0,             # this many standing instructions ride along with every message, inside the budget
    "standing_on_top": False,  # every standing instruction rides along with every message, beside the budget
}

# Words that point back at the message before.
POINTERS = {"he", "she", "him", "her", "his", "hers", "they", "them", "their", "theirs", "it", "its"}

# Who is who for the made-up person, as a list the app does not have today. With "who"
# on, a question that says "my sister" and names nobody is searched as if it had said Ruth.
WHO = {"sister": "ruth", "mother": "june", "mom": "june", "father": "walt", "dad": "walt", "dog": "biscuit",
       "niece": "ana", "brother-in-law": "theo", "helper": "marco", "accountant": "priya", "neighbor": "nell"}


SHORT = 8  # words


def points_back(q, short=False):
    """The message names nobody and says he, she, it or they; with `short`, it is also no longer than SHORT words."""
    if q["names"] or not POINTERS & set(_words(q["text"])):
        return False
    return not short or len(q["text"].split()) <= SHORT


def who_names(q):
    if q["names"]:
        return []
    text = " " + " ".join(w.strip("?.,!'\"") for w in q["text"].lower().replace("'s", "").split()) + " "
    return sorted({name for word, name in WHO.items() if f" my {word} " in text})

TITLES = {"mr", "mrs", "ms", "dr", "st"}


def _words(s):
    import re
    return re.findall(r"[a-z0-9]+", s.lower())


def _inside(a, b):
    return bool(a) and any(b[i:i + len(a)] == a for i in range(len(b) - len(a) + 1))


def name_share(qnames, stored, how):
    if how == "whole-no-titles":
        qnames = [n for n in qnames if n not in TITLES]
    if not qnames:
        return 0.0
    if how == "pieces":
        st = [s.lower() for s in stored]
        return sum(1 for qn in qnames if any(qn in s or s in qn for s in st)) / len(qnames)
    st = [_words(s) for s in stored]
    if how == "whole-no-titles":
        st = [s for s in st if not (len(s) == 1 and s[0] in TITLES)]
    return sum(1 for qn in qnames if any(_inside(_words(qn), s) or _inside(s, _words(qn)) for s in st)) / len(qnames)


# memory::SPEAKS_OF_THE_PERSON
SPEAKS = {"i", "me", "my", "mine", "myself", "we", "us", "our", "ours"}


def speaks_of_the_person(q, src):
    """Whether the searched message says I, me, my, we ... as a word of its own. A run made
    since 2026-12-26 recorded what the app's own code decided for the message as searched."""
    if src is q and "at_least" in q:
        return q["at_least"] > 0
    return bool(SPEAKS & set(_words(src.get("text", q["text"]))))


def ruled_candidates(q, mem, rule):
    src = q
    if q.get("joined") and (rule["joined"] == "always" or (rule["joined"] == "points-back" and points_back(q))
                            or (rule["joined"] == "short-points-back" and points_back(q, short=True))):
        src = q["joined"]
    elif rule["named"] and q.get("named"):
        src = q["named"]
    names = list(src["names"])
    extra = who_names(q) if rule["who"] else []
    scored = []
    for mid, sem, ent, ns, tags in src["every"]:
        if mem[mid]["state"] != "current":
            continue  # the search leaves out what was replaced, finished or has run out
        if rule["names"] != "pieces" or extra:
            ent = name_share(names + extra, mem[mid]["names_stored"], rule["names"])
        if rule["name_weight"] is None:
            base = ent * 0.6 + sem * 0.4 if ent > 0 else sem
        else:
            base = sem + rule["name_weight"] * ent
        score = base + (0.05 if ns else 0.0) + 0.25 * tags
        scored.append((mid, score, score >= rule["bar"] or (rule["name_floor"] and ent > 0)))
    scored.sort(key=lambda c: -c[1])
    # the best ones of a message that speaks of the person pass whatever they score
    places = rule["at_least"] if rule["at_least"] and speaks_of_the_person(q, src) else 0
    out = [(mid, score) for n, (mid, score, passes) in enumerate(scored) if passes or n < places]
    if rule["within"] is not None and out:
        out = [c for c in out if c[1] >= out[0][1] - rule["within"]]
    return out


def ruled_links(found, run, mem, rule):
    order = run["link_order"]
    have, out = set(found), []
    for mid in found:
        for other in order.get(str(mid), []):
            if len(out) >= MAX_LINKED:
                return out
            if other in have or other in out:
                continue
            if mem[other]["state"] in ("replaced", "done"):
                continue
            if rule["links_skip_run_out"] and mem[other]["state"] == "ran out":
                continue
            out.append(other)
    return out


def as_ruled(rule):
    def pick(q, model, run, mem):
        _, _, limit, budget = model
        found = [c[0] for c in ruled_candidates(q, mem, rule)][:limit]
        linked = [] if rule["links"] == "none" else ruled_links(found, run, mem, rule)
        standing = []
        if rule["always"]:
            standing = [m["id"] for m in run["memories"] if "standing" in m["subjects"] and m["state"] == "current"][:rule["always"]]
        if rule["links"] in ("after", "none"):
            chain = found + linked
        else:
            places = rule["links"][{30: 0, 7: 1, 4: 2}[budget]] if isinstance(rule["links"], tuple) else rule["links"]
            keep = min(places, len(linked), max(0, budget - len(standing) - 1))
            head = max(0, budget - len(standing) - keep)
            chain = found[:head] + linked[:keep] + found[head:] + linked[keep:]
        chain = standing + [m for m in chain if m not in standing]
        handed = chain[:budget]
        if rule["standing_on_top"]:
            on_top = [m["id"] for m in run["memories"] if "standing" in m["subjects"] and m["state"] == "current"]
            handed = on_top + [m for m in handed if m not in on_top]
        shown = handed if rule["shown"] == "handed" else found + linked
        return {"found": found, "linked": linked, "shown": shown, "handed": handed}
    return pick


W = {"names": "whole", "links_skip_run_out": True}   # the two corrections, under every trial below

RULES = [
    ("as the app does it today", {}),
    ("1. names met as whole words", {"names": "whole"}),
    ("2. linked memories that ran out are left out", {"links_skip_run_out": True}),
    ("1 and 2 together", W),
    ("then: a short follow-up searched with the message before", dict(W, joined="short-points-back")),
    ("then: any message that says he, she, it, they searched so", dict(W, joined="points-back")),
    ("then: every message searched with the one before", dict(W, joined="always")),
    ("then: the person's name in place of I and my", dict(W, named=True)),
    ("then: my sister also searches by her name", dict(W, who=True)),
    ("then: every standing instruction rides along, beside the budget", dict(W, standing_on_top=True)),
    ("then: places kept for linked memories 8 / 2 / 1", dict(W, links=(8, 2, 1))),
    ("then: places kept for linked memories 4 / 2 / 1", dict(W, links=(4, 2, 1))),
    ("then: places kept for linked memories 0 / 2 / 1", dict(W, links=(0, 2, 1))),
    ("then: places kept for linked memories 0 / 3 / 2", dict(W, links=(0, 3, 2))),
    ("then: nothing more than 0.25 under the best", dict(W, within=0.25)),
    ("then: nothing more than 0.15 under the best", dict(W, within=0.15)),
    ("follow-up, who is who, standing beside, linked 0 / 2 / 1", dict(W, joined="short-points-back", who=True, standing_on_top=True, links=(0, 2, 1))),
]


def one_line(c):
    cells = []
    for m in MODELS:
        s = c[m[0]][0]
        cells += [f'{s["needed memories handed"]}', f'{s["questions with every needed memory handed"]}', f'{s["handed"]}', f'{s["handed: off the subject"]}', f'{s["handed for questions that need none"]}', f'{s["handed though no longer current"]}']
    return cells


def compare(run, mem, rules):
    head = ["rule"]
    for m in MODELS:
        head += [f"{m[0]}: needed of 110", "complete of 78", "handed", "off subject", "for none", "not current"]
    rows = []
    for label, change in rules:
        rule = dict(APP, **change)
        rows.append([label] + one_line(count(run, mem, as_ruled(rule))))
    return table(rows, head)


PLACES = (1, 4, 7, 10, 30)


def app_score(meaning, names, namespace, tags):
    """memory::hybrid_score with the app's weights."""
    return (names * 0.6 + meaning * 0.4 if names > 0 else meaning) + (0.05 if namespace else 0.0) + 0.25 * tags


def places(run, mem):
    """Where each needed memory stands among the current memories, by three orders."""
    orders = [
        ("meaning alone, no bar", lambda e: e[1], False),
        ("the app's score, no bar", lambda e: app_score(e[1], e[2], e[3], e[4]), False),
        ("the app's score, as the search returns it", lambda e: app_score(e[1], e[2], e[3], e[4]), True),
    ]
    needed = sum(len(q["needs"]) for q in run["questions"])
    rows = []
    for label, score, returned_only in orders:
        within = dict.fromkeys(PLACES, 0)
        for q in run["questions"]:
            pool = [e for e in q["every"] if mem[e[0]]["state"] == "current"]
            if returned_only:
                back = {mid for mid, _ in q["candidates"]}
                pool = [e for e in pool if e[0] in back]
            order = sorted(pool, key=score, reverse=True)
            place = {e[0]: n + 1 for n, e in enumerate(order)}
            for mid in q["needs"]:
                for p in PLACES:
                    within[p] += place.get(mid, 10 ** 6) <= p
        rows.append([label] + [str(within[p]) for p in PLACES])
    out = [f'Needed memories ({needed} in all) within the first places, among the current memories\n',
           table(rows, ["order"] + [f"first {p}" for p in PLACES])]
    # how many memories the bar lets through
    current = [m["id"] for m in run["memories"] if m["state"] == "current"]
    rows = []
    for label, pick in (("questions that need none", lambda q: not q["needs"]), ("questions that need a memory", lambda q: bool(q["needs"]))):
        qs = [q for q in run["questions"] if pick(q)]
        by_meaning = [sum(1 for e in q["every"] if e[1] >= APP["bar"] and mem[e[0]]["state"] == "current") for q in qs]
        returned = [len(q["candidates"]) for q in qs]
        rows.append([label, str(len(qs)), f"{min(by_meaning)} / {int(statistics.median(by_meaning))} / {max(by_meaning)}",
                     f"{min(returned)} / {int(statistics.median(returned))} / {max(returned)}"])
    out += [f'\nOf the {len(current)} current memories, how many pass (fewest / middle / most)\n',
            table(rows, ["", "questions", f"the bar of {APP['bar']} by meaning alone", "returned by the search"])]
    best = [max(e[1] for e in q["every"] if e[0] in q["needs"]) for q in run["questions"] if q["needs"]]
    none = [max(e[1] for e in q["every"]) for q in run["questions"] if not q["needs"]]
    out.append(f'\nThe best meaning score of a needed memory: lowest {min(best):.2f}, middle {statistics.median(best):.2f}. '
               f'The best meaning score of any memory for a question that needs none: lowest {min(none):.2f}, middle {statistics.median(none):.2f}, highest {max(none):.2f}.')
    return "\n".join(out)


BARS = (0.15, 0.20, 0.225, 0.25, 0.275, 0.30, 0.325, 0.35, 0.40, 0.45, 0.50)


def bars(run, mem):
    """The bar moved, everything else as the app does it. One table for each model."""
    n_none = sum(1 for q in run["questions"] if q["kind"] == "none")
    out = []
    def rows_for(model, rules):
        rows = []
        for label, change in rules:
            s = count(run, mem, as_ruled(dict(APP, **change)))[model[0]][0]
            rows.append([label, f'{s["needed memories handed"]}', f'{s["questions with every needed memory handed"]}',
                         f'{s["questions with no needed memory handed"]}', f'{s["handed"]}', f'{s["handed"] / s["questions"]:.1f}',
                         f'{s["handed: off the subject"]}', f'{s["handed for questions that need none"]} on {s["questions that need none and got some"]}'])
        return rows
    head = ["", "needed handed, of 110", "questions complete, of 78", "questions with none of theirs, of 78", "handed in all", "handed for one question", "off the subject", f"for the {n_none} questions that need none"]
    for model in MODELS:
        rules = [(f'bar {b:.3f}'.rstrip("0").rstrip(".") + (" (the app)" if b == APP["bar"] else ""), {"bar": b}) for b in BARS]
        rules += [(f'bar {b:.3f}'.rstrip("0").rstrip(".") + ", no message handed its best whatever they score", {"bar": b, "at_least": 0}) for b in (0.275, 0.35) if APP["at_least"]]
        out.append(f'### {model[1]}: at most {model[3]} handed, the search returns up to {model[2]}\n\n' + table(rows_for(model, rules), head))
    # A second rule beside a lower bar: nothing that scores far under the best one.
    second = []
    for b in (0.20, 0.25, 0.30):
        for w in (None, 0.30, 0.25, 0.20, 0.15):
            second.append((f'bar {b:.2f}' + (", all that pass" if w is None else f', nothing more than {w:.2f} under the best'), {"bar": b, "within": w}))
    for model in MODELS:
        out.append(f'### {model[1]}, a lower bar with a second rule\n\n' + table(rows_for(model, second), head))
    return "\n\n".join(out)


def main():
    run, mem = load()
    if len(sys.argv) > 1 and sys.argv[1] == "bar":
        print(f'The embedding model: {run.get("model_call", "as the app calls it")}\n')
        print(bars(run, mem))
        return
    if len(sys.argv) > 1 and sys.argv[1] == "places":
        print(f'The embedding model: {run.get("model_call", "as the app calls it")}\n')
        print(places(run, mem))
        return
    c = count(run, mem, as_the_app)
    if len(sys.argv) > 1 and sys.argv[1] in ("misses", "wrong"):
        for model in MODELS:
            print(f"\n== {model[1]} ==")
            for q in run["questions"]:
                r = q[model[0]]
                if sys.argv[1] == "misses":
                    missing = [m for m in q["needs"] if m not in r["handed"]]
                    if missing:
                        rank = {mid: i + 1 for i, (mid, _) in enumerate(q["candidates"])}
                        print(f'{q["id"]} {q["kind"]:8} {q["text"][:70]!r} names={q["names"]}')
                        for m in missing:
                            where = f'place {rank[m]} of {len(q["candidates"])}' if m in rank else "not returned by the search"
                            print(f'      missing: {mem[m]["key"]} ({where})')
                else:
                    off = [m for m in r["handed"] if kind_of(q, m, mem) == "off the subject"]
                    if off:
                        print(f'{q["id"]} {q["kind"]:8} {q["text"][:60]!r} names={q["names"]}: {len(off)} of {len(r["handed"])} off: ' + ", ".join(mem[m]["key"] for m in off[:12]))
        return
    states = collections.Counter(m["state"] for m in run["memories"])
    print(f'{len(run["memories"])} memories ({", ".join(f"{n} {s}" for s, n in states.most_common())}), {len(run["links"])} links, {len(run["questions"])} questions\n')
    print(summary(c, "As the app does it today"))
    print()
    print(kinds(c, "By kind of question, as the app does it today"))
    # the rules engine gives back the app's own lists under the app's rule
    mine = as_ruled(APP)
    for q in run["questions"]:
        for model in MODELS:
            a, b = mine(q, model, run, mem), q[model[0]]
            assert a == b, f'{q["id"]} {model[0]}: the engine and the app differ'
    print("\n### Other rules\n")
    print(compare(run, mem, RULES))


if __name__ == "__main__":
    main()
