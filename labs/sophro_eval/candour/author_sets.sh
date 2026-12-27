#!/usr/bin/env bash
# Grok and GPT each write a balance set (Matt, 2026-12-05). Keys come from the desktop's own env
# file into this shell only. Then QSET="grok gpt" ./run_probe.sh runs them over the local models
# and QSET="grok gpt" ./run_claude.sh over Claude.
set -u
cd "$(dirname "$0")"
ENV="$HOME/.local/share/zynkbot/.env"
export OPENAI_API_KEY=$(grep -m1 '^XAI_API_KEY=' "$ENV" | cut -d= -f2-)
python3 -I author_set.py https://api.x.ai/v1 grok-4.7 balance_questions_grok.txt results/author_grok.json
export OPENAI_API_KEY=$(grep -m1 '^OPENAI_API_KEY=' "$ENV" | cut -d= -f2-)
python3 -I author_set.py https://api.openai.com/v1 gpt-5.5 balance_questions_gpt.txt results/author_gpt.json
unset OPENAI_API_KEY
