"""Replay of the on-phone voice profile trainer (WakeVerifierTrainer.kt) on a copy of a
phone's wake_triggers folder: the same features, the same balanced logistic regression by
full-batch gradient descent, the same threshold and the same five folds by clip.

Used on 2026-12-09 (KI-158) to measure the rules that decide whether a newly trained
profile replaces the one in use, and which clips are filed as "not the owner".
The clips are personal and stay outside the repository. <phone dir> is a copy of the
phone's files/zynkbot holding wake_triggers/, wake-word-models/ and logs/wake.log:

    python3 replay.py check   <phone dir>   the replay gives the scores the phone logged
    python3 replay.py history <phone dir>   the phone's days again, old rules and new
    python3 replay.py planted <phone dir>   the owner's clips wrongly filed, and taken back out

"old" is the app up to 2026-12-09: a candidate must match the numbers on record for the
profile in use, every clip filed "not the owner" teaches, nothing is capped, ten new false
clips start a training. "new" is KI-158: a working profile (KEEP_BAR, STOP_BAR) takes the
place of the one in use, the app's own "not the owner" guesses get a second look, the
newest MAX_FALSE stay and only the newest WITH_COPIES of them keep their noisy copies,
twenty-five new false clips start a training.
"""
import sys, os, json, re
import numpy as np

FEATS = 192

def read_feat(path):
    try:
        v = np.array(open(path).read().split(), dtype=np.float32)
        return v if v.size == FEATS else None
    except Exception:
        return None

def read_aug(path):
    try:
        lines = open(path).read().splitlines()
        if not lines or lines[0] != "v1": return []
        rows = [np.array(l.split()[1:], dtype=np.float32) for l in lines[1:]]
        rows = [r for r in rows if r.size == FEATS]
        return rows if len(rows) == 4 else []
    except Exception:
        return []

def load(folder):
    """Every labelled clip: stem, label (1 real, 0 false), label text, clean row, noisy rows."""
    names = set(os.listdir(folder))
    clips = []
    for n in sorted(names):
        if not n.endswith(".feat") or n.endswith(".aug.feat"): continue
        stem = n[:-5]
        real, false = stem + ".real" in names, stem + ".false" in names
        if real == false: continue
        row = read_feat(os.path.join(folder, n))
        if row is None: continue
        text = open(os.path.join(folder, stem + (".real" if real else ".false"))).read().strip()
        aug = read_aug(os.path.join(folder, stem + ".aug.feat")) if stem + ".aug.feat" in names else []
        clips.append(dict(stem=stem, y=1 if real else 0, text=text, clean=row, aug=aug))
    return clips

def generic(path):
    rows = json.load(open(path))["rows"]
    return [np.array(r, dtype=np.float32) for r in rows if len(r) == FEATS]

def rows_of(c): return [c["clean"]] + list(c["aug"])

def fit(pos, neg, iters=1500, lr=0.05, c=0.05):
    """WakeVerifierTrainer.fit: standardise over all rows, class-balanced, L2, 1500 steps."""
    X = np.vstack([pos, neg]).astype(np.float32)
    n = len(X); y = np.r_[np.ones(len(pos), np.float32), np.zeros(len(neg), np.float32)]
    mean = X.mean(0); scale = X.std(0); scale[scale == 0] = 1
    Z = (X - mean) / scale
    sw = np.where(y == 1, n / (2.0 * len(pos)), n / (2.0 * len(neg))).astype(np.float32)
    lam = 1.0 / (c * n)
    w = np.zeros(FEATS, np.float32); b = np.float32(0)
    for _ in range(iters):
        p = 1.0 / (1.0 + np.exp(-(Z @ w + b)))
        g = (p - y) * sw
        w = w - lr * (Z.T @ g / n + lam * w)
        b = b - lr * (g.sum() / n)
    return dict(mean=mean, scale=scale, coef=w, intercept=float(b))

def score(m, X):
    X = np.atleast_2d(np.asarray(X, dtype=np.float32))
    z = ((X - m["mean"]) / m["scale"]) @ m["coef"] + m["intercept"]
    return 1.0 / (1.0 + np.exp(-z))

def threshold(m, pos_rows):
    s = np.sort(score(m, pos_rows))
    return float(np.clip(s[int((len(s) - 1) * 0.05)], 0.05, 0.5))

def train(pos, neg):
    """A profile the way trainIfDue makes it: all rows, threshold from the owner's rows."""
    pr = np.array([r for c in pos for r in rows_of(c)]); nr = np.array([r for c in neg for r in rows_of(c)])
    m = fit(pr, nr); m["threshold"] = threshold(m, pr); return m

def held_out(pos, neg, folds=5, detail=False):
    """WakeVerifierTrainer.heldOut: folds by clip, tested on each clip's clean row."""
    kept = stopped = 0; ps = np.zeros(len(pos)); ns = np.zeros(len(neg)); pt = np.zeros(len(pos)); nt = np.zeros(len(neg))
    for k in range(folds):
        trp = [c for i, c in enumerate(pos) if i % folds != k]; trn = [c for i, c in enumerate(neg) if i % folds != k]
        m = train(trp, trn)
        for i, c in enumerate(pos):
            if i % folds == k: ps[i] = score(m, c["clean"])[0]; pt[i] = m["threshold"]
        for i, c in enumerate(neg):
            if i % folds == k: ns[i] = score(m, c["clean"])[0]; nt[i] = m["threshold"]
    keep = float((ps >= pt).mean()); stop = float((ns < nt).mean())
    return (keep, stop, ps, ns, pt, nt) if detail else (keep, stop)

def profile_from_json(path):
    p = json.load(open(path))
    return dict(mean=np.array(p["mean"], np.float32), scale=np.array(p["scale"], np.float32),
                coef=np.array(p["coef"], np.float32), intercept=float(p["intercept"]), threshold=float(p["threshold"]),
                trained=p.get("trained", ""), keep=p.get("heldout_keep"), stop=p.get("heldout_stop"))


# ── the rules of 2026-12-09 (KI-158), as in WakeVerifierTrainer.kt ───────────────────────

KEEP_BAR, STOP_BAR = 0.845, 0.90      # AUTO_ENFORCE_KEEP, AUTO_ENFORCE_STOP
MAX_FALSE, WITH_COPIES = 2000, 300    # MAX_FALSE_CLIPS, FALSE_CLIPS_WITH_COPIES
GENERIC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "zynkbot_rust", "src-tauri", "gen",
                       "android", "app", "src", "main", "assets", "wake-word-models", "generic_negatives.json")

def scores(m, C): return np.array([score(m, c["clean"])[0] for c in C]) if C else np.zeros(0)

def second_look(pos, trusted, auto):
    """WakeVerifierTrainer.secondLook: which of the app's own "not the owner" guesses a profile
    taught without them (the owner's clips against `trusted`) takes for the owner."""
    if not pos or not trusted or not auto: return np.zeros(len(auto), bool)
    a = train(pos, trusted)
    return scores(a, auto) >= a["threshold"]

def replay(clips, gen, rules, start=None, cut=""):
    """The clips in the order they arrived, each judged by the profile in use at that moment.
    `start`: a profile to begin from (the phone's own file) with the clips up to `cut` already
    held; without it the first profile is taught at 20 real clips, as on the phone."""
    new = rules == "new"; every = 25 if new else 10
    pos = [c for c in clips if c["y"] == 1 and c["stem"][:13] <= cut] if start else []
    neg = [c for c in clips if c["y"] == 0 and c["stem"][:13] <= cut] if start else []
    cur = dict(start) if start else None; rec = (start["keep"], start["stop"]) if start else None
    tp, arrived = len(pos), 0
    r = dict(kept=0, real=0, through=0, false=0, taught=0, used=0, left_out=0)
    def tidy():
        nonlocal neg
        if not new: return
        like = second_look(pos, gen, neg); r["left_out"] += int(like.sum())
        neg = [c for c, x in zip(neg, like) if not x][-MAX_FALSE:]
        neg = [dict(c, aug=[]) if i < len(neg) - WITH_COPIES else c for i, c in enumerate(neg)]
    if start: tidy()
    for c in clips:
        if start and c["stem"][:13] <= cut: continue
        if cur is not None:
            ok = score(cur, c["clean"])[0] >= cur["threshold"]
            if c["y"] == 1: r["real"] += 1; r["kept"] += int(ok)
            else: r["false"] += 1; r["through"] += int(ok)
        (pos if c["y"] == 1 else neg).append(c); arrived += 1 - c["y"]
        if len(pos) < 20 or not (cur is None or len(pos) >= tp + 5 or arrived >= every): continue
        tidy(); N = neg + gen
        keep, stop = held_out(pos, N); tp, arrived = len(pos), 0; r["taught"] += 1
        if cur is None: use = True
        elif new: use = keep >= KEEP_BAR and stop >= STOP_BAR
        else: use = not (keep < rec[0] - 0.01 or stop < rec[1] - 0.01 or keep + stop < rec[0] + rec[1])
        if use: cur = train(pos, N); rec = (keep, stop); r["used"] += 1
    return r

def phone(folder):
    clips = load(os.path.join(folder, "wake_triggers")); clips.sort(key=lambda c: c["stem"])
    gen = [dict(stem="generic", y=0, text="generic", clean=g, aug=[]) for g in generic(GENERIC)]
    return clips, gen, profile_from_json(os.path.join(folder, "wake-word-models", "hey_zynk_verifier.json"))

def line(name, r):
    print("  %-10s kept %d of %d of the owner's wakes, let %d of %d false triggers through; %d profiles taught, %d came into use%s"
          % (name, r["kept"], r["real"], r["through"], r["false"], r["taught"], r["used"],
             "; %d guesses left out by the second look" % r["left_out"] if r["left_out"] else ""), flush=True)

if __name__ == "__main__" and len(sys.argv) > 2:
    cmd, folder = sys.argv[1], sys.argv[2]
    clips, gen, prof = phone(folder)
    pos = [c for c in clips if c["y"] == 1]; neg = [c for c in clips if c["y"] == 0]
    print("%d labelled clips: %d real, %d false; %d built-in negatives; profile in use: %s" % (len(clips), len(pos), len(neg), len(gen), prof["trained"]))
    if cmd == "check":
        by = {c["stem"]: c for c in clips}; d = []; last = None
        for l in open(os.path.join(folder, "logs", "wake.log"), errors="ignore"):
            m = re.search(r"Wake word detected! score=([0-9.]+).*verifier=([0-9.]+)", l)
            if m: last = float(m.group(2)); continue
            m = re.search(r"Trigger clip saved: (\S+)\.wav", l)
            if m and last is not None:
                if m.group(1) in by: d.append(abs(float(score(prof, by[m.group(1)]["clean"])[0]) - last))
                last = None
        print("%d logged detections matched to clips; largest difference from the phone's own score %.4f" % (len(d), max(d) if d else -1))
    elif cmd == "history":
        cut = re.sub(r"(\d{4})-(\d\d)-(\d\d) (\d\d):(\d\d)", r"\1\2\3-\4\5", re.search(r"\d{4}-\d\d-\d\d \d\d:\d\d", prof["trained"]).group(0))
        print("From the first profile on, each clip judged by the profile in use when it arrived:")
        for rules in ("old", "new"): line(rules, replay(clips, gen, rules))
        print("From the phone's own profile (%s) and the clips it held then:" % cut)
        for rules in ("old", "new"): line(rules, replay(clips, gen, rules, start=prof, cut=cut))
    elif cmd == "planted":
        rng = np.random.default_rng(11); held = neg[-1200:-600]; later = neg[-600:]
        van = lambda c: dict(c, clean=c["aug"][3], aug=[])     # the clip's road-noise copy at 5 dB, as if said in a vehicle
        for name, as_said in (("ordinary wakes", lambda c: c), ("wakes over road noise", van)):
            out = {False: [], True: []}
            for _ in range(20):
                i = rng.permutation(len(pos)); test = [pos[k] for k in i[:16]]; planted = [dict(as_said(pos[k]), y=0) for k in i[16:26]]; rest = [pos[k] for k in i[26:]]
                for look in (False, True):
                    like = second_look(rest, gen, held + planted) if look else np.zeros(len(held) + 10, bool)
                    m = train(rest, [c for c, x in zip(held + planted, like) if not x] + gen)
                    out[look].append((like[len(held):].sum(), (scores(m, test) >= m["threshold"]).mean(), (scores(m, [van(c) for c in test]) >= m["threshold"]).mean(),
                                      (scores(m, later) >= m["threshold"]).sum(), like[:len(held)].sum()))
            print("Ten of the owner's %s filed as not the owner (20 tries, 36 real clips teach, 16 held out):" % name)
            for look in (False, True):
                a = np.array(out[look], float).mean(0)
                print("  %-19s %.1f of the 10 taken back out; held-out wakes kept: ordinary %.0f%%, over road noise %.0f%%; %.1f of %d later false triggers get through; %.1f of %d room clips left out"
                      % ("with the second look" if look else "without", a[0], 100 * a[1], 100 * a[2], a[3], len(later), a[4], len(held)))
