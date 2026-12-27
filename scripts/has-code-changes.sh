#!/usr/bin/env bash
set -euo pipefail

BEFORE="${1:?Give the commit to compare HEAD with.}"
readonly BEFORE
readonly DOCS_DESIGNS_AND_SITE='^(docs|design|site)/|^[^/]*\.md$'
readonly READ_BY_A_TEST='^docs/adrs/0006-system\.md$'

if ! changed=$(git diff --name-only --no-renames "$BEFORE" HEAD) || [ -z "$changed" ]; then
    echo true
elif grep -qvE "$DOCS_DESIGNS_AND_SITE" <<<"$changed" || grep -qE "$READ_BY_A_TEST" <<<"$changed"; then
    echo true
else
    echo false
fi
