#!/usr/bin/env bash
# Print the CHANGELOG.md section for a version. Fails if the section is missing or empty.
# Usage: packaging/release-notes.sh [version]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)}"
version="${version#v}"

notes="$(awk -v head="## [$version]" '
  index($0, head) == 1 { found = 1; next }
  found && /^## / { exit }
  found { print }
' "$root/CHANGELOG.md")"

if ! grep -q '^- ' <<<"$notes"; then
  echo "CHANGELOG.md has no entries for $version. Add a '## [$version] - YYYY-MM-DD' section." >&2
  exit 1
fi

printf '%s\n' "$notes" | sed '/./,$!d'
