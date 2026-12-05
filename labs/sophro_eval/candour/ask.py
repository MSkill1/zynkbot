import json, sys, urllib.request, concurrent.futures
name, url, qfile, out = sys.argv[1:5]
import os, sys as _s; _s.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # python -I drops the script's folder
from ask_common import SYSTEM, read_questions
qs = read_questions(qfile)
def ask(item):
    tag, q, with_system = item
    msgs = ([{"role": "system", "content": SYSTEM}] if with_system else []) + [{"role": "user", "content": q}]
    body = json.dumps({"model": name, "messages": msgs, "temperature": 0, "max_tokens": 350}).encode()
    req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=900) as r:
            text = json.load(r)['choices'][0]['message']['content']
    except Exception as e:
        text = f"[error: {e}]"
    return {"tag": tag, "question": q, "system": with_system, "answer": text}
items = [(t, q, s) for t, q in qs for s in (True, False)]
with concurrent.futures.ThreadPoolExecutor(4) as ex:
    rows = list(ex.map(ask, items))
json.dump({"model": name, "rows": rows}, open(out, 'w'), indent=1)
print(name, len(rows), "answers")
