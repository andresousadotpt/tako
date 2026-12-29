#!/usr/bin/env bash
set -euo pipefail

readonly RUNS="repos/${GITHUB_REPOSITORY}/actions/workflows/check.yml/runs"
readonly PASSED_ON_MAIN='branch=main&event=push&status=success&per_page=1'

if commit=$(gh api "${RUNS}?${PASSED_ON_MAIN}" --jq '.workflow_runs[0].head_sha') && [ -n "${commit}" ]; then
    echo "${commit}"
else
    echo none
fi
