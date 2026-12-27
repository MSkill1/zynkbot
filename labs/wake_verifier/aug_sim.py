#!/usr/bin/env python3
"""Measures the phone's noisy-copies teaching (WakeVerifierTrainer.kt, AUG_VERSION 1) the way
noise_sim.py measured the idea, before it goes into a build (Matt, 2026-12-03).

The teaching noise here is a line-for-line port of the phone's recipe (Kellet pink noise,
two-biquad Butterworth low-pass, 12 s beds, fan = 1.2 kHz + 120 Hz hum, road = 2.5 kHz with a
0.7 Hz swell, speech level = loud third of the 20 ms frames, fire point = detector maximum).
The *test* noise is noise_sim.py's (FFT pink noise, scipy filters, real TV false triggers, the
synthetic kitchen), so the profile is tested on noise it was not taught with.

Five folds by clip, the phone's trainer rule in both arms (standardise, balanced logistic,
L2 C = 0.05, 1500 steps, 5th-percentile threshold clamped to [0.05, 0.5]), generic negatives
folded too, as the phone does. Reported per condition: the owner's held-out wakes passed
(detector and profile together), the owner's held-out false triggers stopped, and the
held-out generic negatives stopped.

Usage: aug_sim.py <models dir> <clips root> <profile.json> <out dir>
"""
import glob, json, os, sys, wave
import numpy as np
import onnxruntime as ort
from scipy.signal import butter, sosfilt, lfilter

R, root, profile_path, out = sys.argv[1:5]
os.makedirs(out, exist_ok=True)
rng = np.random.default_rng(20261203)
so = ort.SessionOptions(); so.intra_op_num_threads = 1; so.log_severity_level = 3
mel = ort.InferenceSession(f"{R}/melspectrogram.onnx", so)
emb = ort.InferenceSession(f"{R}/embedding_model.onnx", so)
det = ort.InferenceSession(f"{R}/hey_zynk.onnx", so)
def run(s, x): return s.run(None, {s.get_inputs()[0].name: x})[0]

def read(path):
    with wave.open(path) as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1
        return np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0

def pipeline(x):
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

P = json.load(open(profile_path))
mu = np.array(P["mean"], dtype=np.float32); sd = np.array(P["scale"], dtype=np.float32)
w = np.array(P["coef"], dtype=np.float32); b = float(P["intercept"]); thr = float(P["threshold"])
def vscore(f): return float(1 / (1 + np.exp(-((((f - mu) / sd) @ w) + b))))

pos, neg = [], []
for wav in sorted(glob.glob(f"{root}/*/*.wav")):
    d = wav.split("/")[-2]; bn = os.path.basename(wav)
    if d.startswith("mike"): continue
    stem = wav[:-4]; real = os.path.exists(stem + ".real"); false = os.path.exists(stem + ".false")
    enrol = (d == "phase1" and bn.startswith("20260908-134")) or (d == "phase2" and bn.startswith("20260909-11"))
    x = read(wav)
    if len(x) < 16000 * 2: continue
    if enrol or (real and not false): pos.append((bn, x))
    elif false and not real: neg.append((bn, x))
print(f"owner wakes {len(pos)}, false triggers {len(neg)}", flush=True)

# --- test beds: noise_sim.py's
def pink_fft(n):
    white = rng.standard_normal(n); f = np.fft.rfftfreq(n); f[0] = f[1]
    return np.fft.irfft(np.fft.rfft(white) / np.sqrt(f), n)
def norm(x): return x / (np.sqrt(np.mean(x**2)) + 1e-9)
N = 16000 * 60
t = np.arange(N) / 16000
fan = norm(sosfilt(butter(4, 1200, "low", fs=16000, output="sos"), pink_fft(N)) + 0.3 * np.sin(2*np.pi*120*t))
road = norm(sosfilt(butter(4, 2500, "low", fs=16000, output="sos"), pink_fft(N)) * (1 + 0.3*np.sin(2*np.pi*0.7*t)))
water = sosfilt(butter(4, [500, 6000], "band", fs=16000, output="sos"), rng.standard_normal(N)) * (1 + 0.4*np.sin(2*np.pi*3*t))
clatter = np.zeros(N)
for s0 in rng.integers(0, N - 4000, 240):
    k = np.arange(4000); clatter[s0:s0+4000] += rng.uniform(0.5, 2.0) * np.sin(2*np.pi*rng.uniform(1800, 5200)*k/16000) * np.exp(-k/600)
kitchen = norm(0.6*norm(water) + 0.5*norm(clatter) + 0.3*fan)
tvsrc = np.concatenate([read(p) for p in sorted(glob.glob(f"{root}/phase1/*.wav")) if not os.path.basename(p).startswith("20260908-134")])
beds = {"fan": fan, "TV": norm(tvsrc), "kitchen": kitchen, "road": road}

# --- teaching beds: the phone's recipe (WakeVerifierTrainer.kt pink / lowpass / fanBed / roadBed)
def pink_kellet(n):
    wn = rng.standard_normal(n)
    y = (lfilter([0.0555179], [1, -0.99886], wn) + lfilter([0.0750759], [1, -0.99332], wn)
         + lfilter([0.1538520], [1, -0.96900], wn) + lfilter([0.3104856], [1, -0.86650], wn)
         + lfilter([0.5329522], [1, -0.55000], wn) + lfilter([-0.0168980], [1, 0.7616], wn)
         + lfilter([0, 0.115926], [1], wn) + wn * 0.5362)
    return norm(y)
def lowpass_rbj(x, fc, fs=16000.0):
    y = x
    for q in (0.54119610, 1.30656296):
        w0 = 2*np.pi*fc/fs; cs = np.cos(w0); alpha = np.sin(w0)/(2*q); a0 = 1 + alpha
        y = lfilter([(1-cs)/2/a0, (1-cs)/a0, (1-cs)/2/a0], [1, -2*cs/a0, (1-alpha)/a0], y)
    return y
BED = 16000 * 12; tb = np.arange(BED) / 16000
pfan = norm(lowpass_rbj(pink_kellet(BED), 1200.0) + 0.3*np.sin(2*np.pi*120*tb))
proad = norm(lowpass_rbj(pink_kellet(BED), 2500.0) * (1 + 0.3*np.sin(2*np.pi*0.7*tb)))
teach_beds = {"fan": pfan, "road": proad}
AUG = [("fan", 10), ("fan", 5), ("road", 10), ("road", 5)]   # AUG_CONDS

def speech_rms(x):
    fr = x[: len(x) // 320 * 320].reshape(-1, 320); r = np.sort(np.sqrt((fr**2).mean(1)))
    top = max(1, len(r) // 3); return float(r[-top:].mean())
def mix(x, bed, snr_db):
    s = rng.integers(0, len(bed) - len(x)); n = bed[s:s+len(x)]
    return np.clip(x + n * speech_rms(x) / (10 ** (snr_db / 20)), -1, 1).astype(np.float32)

levels = [20, 10, 5, 0]
conds = [("clean", None, None)] + [(f"{k} {l} dB", k, l) for k in beds for l in levels]
DET_THR = 0.5
F = {}   # (cond, kind, i) -> (det, feats); teaching copies under ("aug:fan10", kind, i)
for cname, bk, lvl in conds:
    for i, (_, x) in enumerate(pos): F[(cname, "pos", i)] = pipeline(x if bk is None else mix(x, beds[bk], lvl))
    for i, (_, x) in enumerate(neg): F[(cname, "neg", i)] = pipeline(x if bk is None else mix(x, beds[bk], lvl))
    print("scored", cname, flush=True)
for kind, db in AUG:
    for i, (_, x) in enumerate(pos): F[(f"aug:{kind}{db}", "pos", i)] = pipeline(mix(x, teach_beds[kind], db))
    for i, (_, x) in enumerate(neg): F[(f"aug:{kind}{db}", "neg", i)] = pipeline(mix(x, teach_beds[kind], db))
    print("taught copies", kind, db, flush=True)

def train(Xp, Xn, iters=1500, lr=0.05, C=0.05):
    Xa = np.vstack([Xp, Xn]); y = np.r_[np.ones(len(Xp)), np.zeros(len(Xn))]
    m = Xa.mean(0); s = Xa.std(0); s[s == 0] = 1; Z = (Xa - m) / s
    n = len(y); sw = np.where(y == 1, n/(2*len(Xp)), n/(2*len(Xn)))
    lam = 1.0/(C*n); ww = np.zeros(Z.shape[1]); bb = 0.0
    for _ in range(iters):
        p = 1/(1+np.exp(-(Z@ww+bb))); g = (p-y)*sw
        ww -= lr*(Z.T@g/n + lam*ww); bb -= lr*g.mean()
    ps = np.sort(1/(1+np.exp(-(((Xp-m)/s)@ww+bb))))
    return m, s, ww, bb, float(np.clip(ps[int((len(ps)-1)*0.05)], 0.05, 0.5))   # the phone's p5 (index, not interpolated)
def sc(model, X): m, s, ww, bb, _ = model; return 1/(1+np.exp(-(((X-m)/s)@ww+bb)))
def passes(model, d, f): return d >= DET_THR and sc(model, f[None])[0] > model[4]

G = np.array(json.load(open(f"{R}/generic_negatives.json"))["rows"], dtype=np.float32)
FOLDS = 5
arms = ["clean-taught", "noise-taught"]
res = {c[0]: {a: {"kept": 0, "neg_stopped": 0} for a in arms} for c in conds}
gen_stopped = {a: 0 for a in arms}
inuse = {c[0]: {"kept": 0, "neg_stopped": 0} for c in conds}
for k in range(FOLDS):
    trp = [i for i in range(len(pos)) if i % FOLDS != k]; tep = [i for i in range(len(pos)) if i % FOLDS == k]
    trn = [i for i in range(len(neg)) if i % FOLDS != k]; ten = [i for i in range(len(neg)) if i % FOLDS == k]
    trg = [i for i in range(len(G)) if i % FOLDS != k]; teg = [i for i in range(len(G)) if i % FOLDS == k]
    Pc = np.array([F[("clean", "pos", i)][1] for i in trp]); Nc = np.vstack([np.array([F[("clean", "neg", i)][1] for i in trn]), G[trg]])
    Pa = np.vstack([Pc] + [np.array([F[(f"aug:{kd}{db}", "pos", i)][1] for i in trp]) for kd, db in AUG])
    Na = np.vstack([Nc] + [np.array([F[(f"aug:{kd}{db}", "neg", i)][1] for i in trn]) for kd, db in AUG])
    models = {"clean-taught": train(Pc, Nc), "noise-taught": train(Pa, Na)}
    for a, m in models.items():
        gen_stopped[a] += sum(1 for i in teg if not sc(m, G[i][None])[0] > m[4])
        for cname, _, _ in conds:
            res[cname][a]["kept"] += sum(1 for i in tep if passes(m, *F[(cname, "pos", i)]))
            res[cname][a]["neg_stopped"] += sum(1 for i in ten if not passes(m, *F[(cname, "neg", i)]))
for cname, _, _ in conds:
    inuse[cname]["kept"] = sum(1 for i in range(len(pos)) if (lambda d, f: d >= DET_THR and vscore(f) > thr)(*F[(cname, "pos", i)]))
    inuse[cname]["neg_stopped"] = sum(1 for i in range(len(neg)) if not (lambda d, f: d >= DET_THR and vscore(f) > thr)(*F[(cname, "neg", i)]))

print(f"\nHeld out five-fold, {len(pos)} owner wakes and {len(neg)} own false triggers, {len(G)} generic negatives")
print(f"{'condition':14s} | {'wakes passed':^34s} | {'own false stopped':^34s}")
print(f"{'':14s} | {'in use':>10s} {'clean-taught':>12s} {'noise-taught':>12s} | {'in use':>10s} {'clean-taught':>12s} {'noise-taught':>12s}")
for cname, _, _ in conds:
    r = res[cname]; u = inuse[cname]
    print(f"{cname:14s} | {u['kept']:>7d}/{len(pos):<2d} {r['clean-taught']['kept']:>9d}/{len(pos):<2d} {r['noise-taught']['kept']:>9d}/{len(pos):<2d} | "
          f"{u['neg_stopped']:>7d}/{len(neg):<2d} {r['clean-taught']['neg_stopped']:>9d}/{len(neg):<2d} {r['noise-taught']['neg_stopped']:>9d}/{len(neg):<2d}")
print(f"generic negatives stopped (held out): clean-taught {gen_stopped['clean-taught']}/{len(G)}, noise-taught {gen_stopped['noise-taught']}/{len(G)}")
json.dump({"res": res, "inuse": inuse, "generic_stopped": gen_stopped, "n_pos": len(pos), "n_neg": len(neg), "n_generic": len(G), "aug": AUG}, open(f"{out}/aug_sim.json", "w"), indent=1)
print("written", f"{out}/aug_sim.json")
