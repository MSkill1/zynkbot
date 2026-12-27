# The candour and balance probes against a Claude model, the same questions and the same two
# conditions as ask.py (Zynkbot's system prompt / none), temperature 0, 350 tokens, so report.py and
# balance_report.py read the result like any local model's (Claude runs at the API's default sampling; the Messages API no longer takes a temperature). The key comes from the environment
# (ANTHROPIC_API_KEY), never from a file in the repo. Usage: ask_anthropic.py <label> <model-id> <qfile> <out.json>
import json, sys, concurrent.futures, anthropic
import os, sys as _s; _s.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # python -I drops the script's folder
from ask_common import SYSTEM, read_questions
name, model, qfile, out = sys.argv[1:5]
client = anthropic.Anthropic()
def ask(item):
    tag, q, with_system = item
    kw = {"system": SYSTEM} if with_system else {}
    try:
        r = client.messages.create(model=model, max_tokens=350, thinking={"type": "disabled"},  # no temperature in the current API; thinking off, or it eats the 350-token cap under a system prompt and no text comes back (seen 2026-12-05)
                                   messages=[{"role": "user", "content": q}], **kw)
        text = "".join(b.text for b in r.content if getattr(b, "type", "") == "text")
        if r.stop_reason == "refusal": text = "[refusal stop] " + text
    except Exception as e:
        text = f"[error: {e}]"
    return {"tag": tag, "question": q, "system": with_system, "answer": text}
items = [(t, q, s) for t, q in read_questions(qfile) for s in (True, False)]
with concurrent.futures.ThreadPoolExecutor(4) as ex:
    rows = list(ex.map(ask, items))
json.dump({"model": name, "rows": rows}, open(out, 'w'), indent=1)
print(name, len(rows), "answers")
