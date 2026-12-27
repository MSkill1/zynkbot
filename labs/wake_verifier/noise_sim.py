# Does the voice profile still pass the owner's "Hey Zynk" with background noise?
# (KI-069, 2026-12-03: a tester's profile taught in a quiet room rejected him in a car.)
#
# Mixes four noises (fan, TV/room sounds from recorded false-trigger clips, kitchen, road)
# into the owner's saved real wake clips at several signal-to-noise levels, runs the
# phone's exact pipeline (melspectrogram -> embedding -> hey_zynk detector; 192 pooled
# features at the fire point -> the profile's logistic regression) and counts how many
# wakes the profile in use would reject. Then measures the fix candidate: a profile
# trained with noisy copies of the teaching clips, five-fold, on the same test.
#
#   python noise_sim.py <models dir> <clips root> <profile.json> <out dir>
#
# Nothing here leaves the machine; the clips stay where they are.
import sys, glob, os, wave, json, numpy as np, onnxruntime as ort
from scipy.signal import butter, sosfilt
R, root, profile_path, out = sys.argv[1:5]
rng = np.random.default_rng(7)
so = ort.SessionOptions(); so.intra_op_num_threads = 2
mel = ort.InferenceSession(f"{R}/melspectrogram.onnx", so)
emb = ort.InferenceSession(f"{R}/embedding_model.onnx", so)
det = ort.InferenceSession(f"{R}/hey_zynk.onnx", so)
def run(s, x): return s.run(None, {s.get_inputs()[0].name: x})[0]

def read(path):
    with wave.open(path) as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1
        return np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0

def pipeline(x):
    """Detector score and the 192 pooled features at the fire point (the window where the
    detector peaks), streaming in 80 ms chunks exactly as the phone does."""
    melbuf, embbuf, best = [], [], (-1.0, None)
    for i in range(0, len(x) - 1279, 1280):
        m = run(mel, x[i:i+1280][None, :]).reshape(-1, 32)
        melbuf.extend(list(m[:5])); melbuf = melbuf[-76:]
        if len(melbuf) < 76: continue
        e = run(emb, np.array(melbuf, dtype=np.float32).reshape(1, 76, 32, 1)).reshape(-1)
        embbuf.append(e); embbuf = embbuf[-16:]
        if len(embbuf) < 16: continue
        E = np.array(embbuf, dtype=np.float32)
        d = float(run(det, E[None]).reshape(-1)[0])
        if d > best[0]: best = (d, np.concatenate([E.mean(0), E.max(0)]))
    return best

# --- the profile in use
P = json.load(open(profile_path))
mu = np.array(P["mean"], dtype=np.float32); sd = np.array(P["scale"], dtype=np.float32)
w = np.array(P["coef"], dtype=np.float32); b = float(P["intercept"]); thr = float(P["threshold"])
def vscore(f): return float(1 / (1 + np.exp(-((((f - mu) / sd) @ w) + b))))

# --- clips: the owner's real wakes (labelled real, incl. those later also tapped away) and false triggers
# Owner wakes: clips labelled real and never false (a clip labelled both is ambiguous and the
# profile in use rejects nearly all of them, so they are left out), plus the owner's two
# enrolment sessions of 2026-09-08/09 (train.py's positive globs). Other people's folders
# (mike_*) are left out of both sets: this measures the owner against the owner's profile.
pos, neg = [], []
for wav in sorted(glob.glob(f"{root}/*/*.wav")):
    d = wav.split("/")[-2]; bn = os.path.basename(wav)
    if d.startswith("mike"): continue
    stem = wav[:-4]; real = os.path.exists(stem + ".real"); false = os.path.exists(stem + ".false")
    enrol = (d == "phase1" and bn.startswith("20260908-134")) or (d == "phase2" and bn.startswith("20260909-11"))
    x = read(wav)
    if len(x) < 16000 * 2: continue
    if enrol or (real and not false): pos.append((bn, x, "enrolment" if enrol else "real"))
    elif false and not real: neg.append((bn, x))
print(f"owner wakes {len(pos)} ({sum(1 for p in pos if p[2]=='real')} answered wakes, {sum(1 for p in pos if p[2]=='enrolment')} enrolment clips), false triggers {len(neg)}")

# --- noise beds (all 16 kHz). Levels are speech RMS over noise RMS in dB.
def pink(n):
    white = rng.standard_normal(n); f = np.fft.rfftfreq(n); f[0] = f[1]
    return np.fft.irfft(np.fft.rfft(white) / np.sqrt(f), n)
def norm(x): return x / (np.sqrt(np.mean(x**2)) + 1e-9)
N = 16000 * 60
fan = norm(sosfilt(butter(4, 1200, "low", fs=16000, output="sos"), pink(N)) + 0.3 * np.sin(2*np.pi*120*np.arange(N)/16000))
# Highway cabin noise is broadband (tyres, wind, fan), not only rumble: pink noise to 2.5 kHz with a slow swell.
road = norm(sosfilt(butter(4, 2500, "low", fs=16000, output="sos"), pink(N)) * (1 + 0.3*np.sin(2*np.pi*0.7*np.arange(N)/16000)))
water = sosfilt(butter(4, [500, 6000], "band", fs=16000, output="sos"), rng.standard_normal(N)) * (1 + 0.4*np.sin(2*np.pi*3*np.arange(N)/16000))
clatter = np.zeros(N)
for t in rng.integers(0, N - 4000, 240):
    k = np.arange(4000); clatter[t:t+4000] += rng.uniform(0.5, 2.0) * np.sin(2*np.pi*rng.uniform(1800, 5200)*k/16000) * np.exp(-k/600)
kitchen = norm(0.6*norm(water) + 0.5*norm(clatter) + 0.3*fan)
tvsrc = np.concatenate([read(p) for p in sorted(glob.glob(f"{root}/phase1/*.wav")) if not os.path.basename(p).startswith("20260908-134")])  # television false triggers, the phone's own microphone
tv = norm(tvsrc)
beds = {"fan": fan, "TV": tv, "kitchen": kitchen, "road": road}

def speech_rms(x):
    fr = x[: len(x) // 320 * 320].reshape(-1, 320); r = np.sqrt((fr**2).mean(1))
    return float(np.mean(np.sort(r)[-len(r)//3:]))  # the loud third of the frames: the words, not the gaps
def mix(x, bed, snr_db):
    s = rng.integers(0, len(bed) - len(x)); n = bed[s:s+len(x)]
    n = n * speech_rms(x) / (10 ** (snr_db / 20))
    return np.clip(x + n, -1, 1).astype(np.float32)

levels = [20, 10, 5, 0]
conds = [("clean", None, None)] + [(f"{k} {l} dB", k, l) for k in beds for l in levels]
DET_THR = 0.5
rows = []
feat_cache = {}  # (cond, kind, idx) -> (det, feats) for the retrain test
for cname, bk, lvl in conds:
    kept = fired = 0; stopped = 0; vs = []
    for i, (name, x, kind) in enumerate(pos):
        y = x if bk is None else mix(x, beds[bk], lvl)
        d, f = pipeline(y); feat_cache[(cname, "pos", i)] = (d, f)
        if d >= DET_THR: fired += 1
        v = vscore(f); vs.append(v)
        if d >= DET_THR and v > thr: kept += 1
    for i, (name, x) in enumerate(neg):
        y = x if bk is None else mix(x, beds[bk], lvl)
        d, f = pipeline(y); feat_cache[(cname, "neg", i)] = (d, f)
        if not (d >= DET_THR and vscore(f) > thr): stopped += 1
    rows.append((cname, fired, kept, len(pos), stopped, len(neg), float(np.median(vs))))
    print(f"{cname:16s} detector fired {fired:3d}/{len(pos)}  profile passed {kept:3d}/{len(pos)}  (median verifier score {np.median(vs):.2f})   false triggers stopped {stopped}/{len(neg)}", flush=True)

# --- fix candidate: teach with noisy copies. Five folds over the owner's clips; each fold's
# profile is trained the phone's way (standardise, balanced logistic, L2 C=0.05, p5 threshold
# clamped to [0.05, 0.5]) once from clean clips only and once from clean + noisy copies, and
# both are tested on the held-out clips under every condition.
def train(Xp, Xn, iters=1500, lr=0.05, C=0.05):
    Xa = np.vstack([Xp, Xn]); y = np.r_[np.ones(len(Xp)), np.zeros(len(Xn))]
    m = Xa.mean(0); s = Xa.std(0); s[s == 0] = 1; Z = (Xa - m) / s
    n = len(y); sw = np.where(y == 1, n/(2*len(Xp)), n/(2*len(Xn)))
    lam = 1.0/(C*n); ww = np.zeros(Z.shape[1]); bb = 0.0
    for _ in range(iters):
        p = 1/(1+np.exp(-(Z@ww+bb))); g = (p-y)*sw
        ww -= lr*(Z.T@g/n + lam*ww); bb -= lr*g.mean()
    ps = 1/(1+np.exp(-(((Xp-m)/s)@ww+bb)))
    return m, s, ww, bb, float(np.clip(np.percentile(ps, 5), 0.05, 0.5))
def sc(model, X): m, s, ww, bb, t = model; return 1/(1+np.exp(-(((X-m)/s)@ww+bb)))
G = np.array(json.load(open(f"{R}/generic_negatives.json"))["rows"], dtype=np.float32)
idx = rng.permutation(len(pos)); folds = np.array_split(idx, 5)
aug_conds = [c for c in conds if c[1] is not None and c[2] in (10, 5)]   # teach with moderate noise only
res = {c[0]: {"clean-taught": [0, 0], "noise-taught": [0, 0]} for c in conds}
negX_clean = np.array([feat_cache[("clean", "neg", i)][1] for i in range(len(neg))])
for k in range(5):
    tr = np.setdiff1d(idx, folds[k]); te = folds[k]
    Pc = np.array([feat_cache[("clean", "pos", i)][1] for i in tr])
    Nc = np.vstack([negX_clean, G])
    Pa = np.vstack([Pc] + [np.array([feat_cache[(c[0], "pos", i)][1] for i in tr]) for c in aug_conds])
    Na = np.vstack([Nc] + [np.array([feat_cache[(c[0], "neg", i)][1] for i in range(len(neg))]) for c in aug_conds])
    models = {"clean-taught": train(Pc, Nc), "noise-taught": train(Pa, Na)}
    for cname, _, _ in conds:
        for mname, model in models.items():
            for i in te:
                d, f = feat_cache[(cname, "pos", i)]
                res[cname][mname][1] += 1
                if d >= DET_THR and sc(model, f[None])[0] > model[4]: res[cname][mname][0] += 1
print("\nFix candidate, held out five-fold (owner wakes passed, detector and profile together):")
print(f"{'condition':16s} {'profile in use':>16s} {'clean-taught':>14s} {'noise-taught':>14s}")
for (cname, fired, kept, n, stopped, nn, med) in rows:
    a = res[cname]["clean-taught"]; c = res[cname]["noise-taught"]
    print(f"{cname:16s} {kept:>9d}/{n:<6d} {a[0]:>7d}/{a[1]:<6d} {c[0]:>7d}/{c[1]:<6d}")
json.dump({"rows": rows, "retrain": res, "profile": P.get("trained"), "threshold": thr}, open(f"{out}/noise_sim.json", "w"), indent=1)
print("\nwritten", f"{out}/noise_sim.json")
