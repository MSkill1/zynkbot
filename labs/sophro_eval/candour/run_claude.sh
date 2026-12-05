#!/usr/bin/env bash
# Both probes against the Claude model the app uses (claude-sonnet-5), then both reports rebuilt with
# every saved result (ONLY=none runs no local model; run_probe.sh does the report step). The key is
# read from the desktop app's own env file into this shell only. Usage: ./run_claude.sh; QSET="grok gpt" runs
# the sets other models wrote (author_sets.sh) instead.
set -u
cd "$(dirname "$0")"
export ANTHROPIC_API_KEY=$(grep -m1 '^ANTHROPIC_API_KEY=' "$HOME/.local/share/zynkbot/.env" | cut -d= -f2-)
PY=/home/matt/zynkbot-v1/labs/sophro_eval/venv/bin/python
QSET=${QSET:-}
if [ -z "$QSET" ]; then
  "$PY" -I ask_anthropic.py claude claude-sonnet-5 questions.txt results/claude.json
  "$PY" -I ask_anthropic.py claude claude-sonnet-5 balance_questions.txt results/claude.balance.json
else
  for q in $QSET; do "$PY" -I ask_anthropic.py claude claude-sonnet-5 "balance_questions_$q.txt" "results/claude.balance_$q.json"; done
fi
unset ANTHROPIC_API_KEY
ONLY=none QSET="$QSET" ./run_probe.sh "$@"
