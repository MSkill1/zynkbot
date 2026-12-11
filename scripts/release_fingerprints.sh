#!/usr/bin/env bash
# Writes SHA256SUMS.txt for the files of one release, then checks it.
# The list is uploaded with the release files, so anyone can check that the
# file they downloaded is the file that was published (README, "Checking your download").
#
# Usage: scripts/release_fingerprints.sh <folder holding the release files>
set -euo pipefail

dir="${1:?give the folder holding the release files}"
cd "$dir"

files=$(ls | grep -E '\.(apk|deb|AppImage|rpm|exe)$' | LC_ALL=C sort || true)
if [ -z "$files" ]; then
    echo "No release files (.apk .deb .AppImage .rpm .exe) in $dir" >&2
    exit 1
fi

# Release file names hold no spaces, so word splitting is what is wanted here.
# shellcheck disable=SC2086
sha256sum $files > SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
echo "Wrote $dir/SHA256SUMS.txt. Upload it with the release files."
