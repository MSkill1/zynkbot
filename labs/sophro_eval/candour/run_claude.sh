#!/usr/bin/env bash
# Both probes against the Claude model the app uses (claude-sonnet-5), then both reports rebuilt with
# every saved result (ONLY=none runs no local model; run_probe.sh does the report step). The key is
# read from the desktop app's own env file into this shell only. Usage: ./run_claude.sh
set -u
cd "$(dirname "$0")"
export ANTHROPIC_API_KEY=$(grep -m1 '^ANTHROPIC_API_KEY=' "$HOME/.local/share/zynkbot/.env" | cut -d= -f2-)
PY=/home/matt/zynkbot-v1/labs/sophro_eval/venv/bin/python
"$PY" -I ask_anthropic.py claude claude-sonnet-5 questions.txt results/claude.json
"$PY" -I ask_anthropic.py claude claude-sonnet-5 balance_questions.txt results/claude.balance.json
unset ANTHROPIC_API_KEY
ONLY=none ./run_probe.sh "$@"
