#!/usr/bin/env bash
set -euo pipefail

LANGUAGE_SERVERS="$(cd "${1:?Give the folder with the TypeScript lockfile.}" && pwd)"
readonly LANGUAGE_SERVERS

check() {
    local name=$1 pinned_program=$2 pinned_version=$3 program version
    program=$(command -v "$name") || { echo "$name isn't on the PATH." >&2; return 1; }
    if [ "$program" != "$pinned_program" ]; then
        echo "The PATH has $program, not the pinned $pinned_program." >&2
        return 1
    fi
    version=$("$program" --version)
    case "$version " in
        "$pinned_version "*) echo "$program: $version" ;;
        *) echo "$name has the version '$version', not '$pinned_version'." >&2; return 1 ;;
    esac
}

rust=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
typescript=$(node -p 'require(process.argv[1]).devDependencies.typescript' "$LANGUAGE_SERVERS/package.json")

check rust-analyzer "$(rustup which rust-analyzer)" "rust-analyzer $rust"
check tsc "$LANGUAGE_SERVERS/node_modules/.bin/tsc" "Version $typescript"
