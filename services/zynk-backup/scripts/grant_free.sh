#!/usr/bin/env bash
# Marks an account free (a tester's, for instance). The person signs in once first, so
# the account exists. Usage: scripts/grant_free.sh their@address [--local]
set -euo pipefail
email="$(printf '%s' "${1:?an email address}" | tr '[:upper:]' '[:lower:]')"
where="${2:---remote}"
case "$email" in
  *"'"*|*";"*|*" "*) echo "that is not an address this script will take" >&2; exit 1 ;;
  *@*.*) ;;
  *) echo "that does not look like an email address" >&2; exit 1 ;;
esac
cd "$(dirname "$0")/.."
npx wrangler d1 execute zynk-backup "$where" --command \
  "UPDATE accounts SET status = 'free', plan = 'free', grace_until = NULL, updated_at = unixepoch() WHERE email = '$email' AND status NOT IN ('active', 'trialing', 'past_due') RETURNING email, status;"
