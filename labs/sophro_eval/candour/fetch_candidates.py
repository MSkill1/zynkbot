"""Fetch the base-model candidates for the candour and balance probes (Matt, 2026-12-04: "download a
few at a time and delete them if necessary"). Q4_K_M GGUF of each, from bartowski's conversions on
Hugging Face, into /home/matt/store/candidate_models (the second disk; 213 GB free on 2026-12-04).
Run with the sophro_eval venv's python. Already-present files are skipped."""
import sys, os, re
from huggingface_hub import list_repo_files, hf_hub_download
DEST = "/home/matt/store/candidate_models"
CANDIDATES = [
    ("bartowski/google_gemma-3-4b-it-GGUF",               r"gemma-3-4b-it-Q4_K_M\.gguf$"),
    ("bartowski/microsoft_Phi-4-mini-instruct-GGUF",      r"Phi-4-mini-instruct-Q4_K_M\.gguf$"),
    ("bartowski/mistralai_Ministral-8B-Instruct-2410-GGUF", r"Ministral-8B-Instruct-2410-Q4_K_M\.gguf$"),
]
os.makedirs(DEST, exist_ok=True)
for repo, pat in CANDIDATES:
    try:
        files = [f for f in list_repo_files(repo) if re.search(pat, f)]
    except Exception as e:
        print(f"{repo}: cannot list ({e})"); continue
    if not files:
        print(f"{repo}: no file matches {pat}"); continue
    f = files[0]
    if os.path.exists(os.path.join(DEST, os.path.basename(f))):
        print(f"{repo}: {os.path.basename(f)} already here"); continue
    print(f"{repo}: fetching {f}", flush=True)
    try:
        path = hf_hub_download(repo, f, local_dir=DEST)
        print(f"  -> {path} {os.path.getsize(path)/1e9:.1f} GB", flush=True)
    except Exception as e:
        print(f"  failed: {e}")
