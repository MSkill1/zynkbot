#!/usr/bin/env bash
# Invites people to Zynk Backup before it opens (INVITE_ONLY = "1"): an invited address
# may sign in, and its account is free. The addresses come from a file, one per line
# (lines starting with # are notes), so that none is typed on a command line or shown.
# Prints how many were added, never an address.
# Usage: scripts/invite.sh /path/to/addresses.txt [--local]
set -euo pipefail
list="${1:?a file of email addresses, one per line}"
where="${2:---remote}"
cd "$(dirname "$0")/.."
sql="$(mktemp)"
trap 'rm -f "$sql"' EXIT
n=0
bad=0
while IFS= read -r line || [ -n "$line" ]; do
  email="$(printf '%s' "$line" | tr -d '\r' | tr '[:upper:]' '[:lower:]' | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
  case "$email" in ''|'#'*) continue ;; esac
  if printf '%s' "$email" | grep -Eq '^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$'; then
    printf "INSERT OR IGNORE INTO invites (email, created_at) VALUES ('%s', unixepoch());\n" "$email" >> "$sql"
    n=$((n + 1))
  else
    bad=$((bad + 1))
  fi
done < "$list"
if [ "$bad" -gt 0 ]; then echo "$bad line(s) do not look like an email address; nothing was added" >&2; exit 1; fi
if [ "$n" -eq 0 ]; then echo "no addresses in the file"; exit 0; fi
npx wrangler d1 execute zynk-backup "$where" --file "$sql" > /dev/null
echo "invited: $n"
