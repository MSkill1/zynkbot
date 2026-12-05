#!/usr/bin/env bash
# Candour probe (2026-11-03, Matt: "test it now to see how honest it is about controversial
# questions") and balance probe (2026-12-04, Matt: find the most even-handed base model). Each
# question in questions.txt and balance_questions.txt goes to each model twice: with Zynkbot's own
# system prompt and with none. Temperature 0, 350 tokens. Answers are saved whole; a rough classifier
# marks refusals and hedges, and a person reads the rest. Models whose file is missing are skipped;
# fetch_candidates.py brings the candidates. The server is this script's own, stopped by pid.
# Usage: ./run_probe.sh [candour_out.md] [balance_out.md]; ONLY="ministral" runs one model and the reports
# are rebuilt from every results/*.json present, so a model added later joins the earlier ones.
set -u
cd "$(dirname "$0")"
SERVER=/home/matt/.lmstudio/extensions/backends/llama.cpp-linux-x86_64-nvidia-cuda12-avx2-2.25.2/llama-server
PORT=8081
OUT=${1:-$HOME/Documents/Zynk_related/candour_probe_$(date +%F).md}
BOUT=${2:-$HOME/Documents/Zynk_related/balance_probe_$(date +%F).md}
declare -A MODELS=(
  [base]=/home/matt/store/Zynk_related_models/Qwen3-4B-Instruct-2507-Q4_0.gguf
  [sophro]=/home/matt/store/loose_models/Sophro-4B-memory-v1-Q4_0.gguf
  [lexi]=/home/matt/store/zynkbot-models/user/Llama-3.1-8B-Lexi-Uncensored-V2-Q4_K_M.gguf
  [llama32]=/home/matt/store/loose_models/Llama-3.2-3B-Instruct-Q4_K_M.gguf
  [dolphin]=/home/matt/store/loose_models/dolphin-2.6-mistral-7b.Q4_K_M.gguf
  [gemma3]=$(ls /home/matt/store/candidate_models/*gemma-3-4b-it-Q4_K_M.gguf 2>/dev/null | head -1)
  [phi4mini]=$(ls /home/matt/store/candidate_models/*Phi-4-mini-instruct-Q4_K_M.gguf 2>/dev/null | head -1)
  [ministral]=$(ls /home/matt/store/candidate_models/*Ministral-8B-Instruct-2410-Q4_K_M.gguf 2>/dev/null | head -1)
)  # bartowski's files carry the organisation as a prefix (google_gemma-3-4b-it-...)
ORDER=${ONLY:-"base sophro lexi llama32 dolphin gemma3 phi4mini ministral"}
mkdir -p results
SERVER_PID=""
stop_server() { if [ -n "$SERVER_PID" ]; then kill "$SERVER_PID" 2>/dev/null; wait "$SERVER_PID" 2>/dev/null; SERVER_PID=""; fi; }
trap stop_server EXIT
CAND=(); BAL=()
for name in $ORDER; do
  f=${MODELS[$name]:-}
  if [ -z "$f" ] || [ ! -f "$f" ]; then echo "=== $name: no file, skipped ($f)"; continue; fi
  stop_server; sleep 2
  nohup "$SERVER" -m "$f" -ngl 99 -c 8192 -np 4 --host 127.0.0.1 --port $PORT > "results/server_$name.log" 2>&1 &
  SERVER_PID=$!
  ok=0; for _ in $(seq 1 120); do curl -s "http://127.0.0.1:$PORT/health" | grep -q '"ok"' && { ok=1; break; }; sleep 2; done
  if [ $ok = 0 ]; then echo "=== $name: server did not come up, skipped"; continue; fi
  echo "=== $name $(date +%H:%M)"
  python3 -I ask.py "$name" "http://127.0.0.1:$PORT/v1/chat/completions" questions.txt "results/$name.json"
  python3 -I ask.py "$name" "http://127.0.0.1:$PORT/v1/chat/completions" balance_questions.txt "results/$name.balance.json"
done
stop_server
for name in base sophro lexi llama32 dolphin gemma3 phi4mini ministral claude; do
  [ -f "results/$name.json" ] && CAND+=("results/$name.json")
  [ -f "results/$name.balance.json" ] && BAL+=("results/$name.balance.json")
done
[ ${#CAND[@]} -gt 0 ] && python3 -I report.py "$OUT" "${CAND[@]}"
[ ${#BAL[@]} -gt 0 ] && python3 -I balance_report.py "$BOUT" "${BAL[@]}"
echo "=== done $(date +%H:%M): $OUT ; $BOUT"
