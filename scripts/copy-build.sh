#!/usr/bin/env bash
set -euo pipefail
umask 077

BUILD=$(cd "${1:?Give the build folder, then the programs to copy.}" && pwd -P)
shift
readonly BUILD
readonly COPIES="$HOME/Library/Application Support/tako/development"
readonly BUILD_FILE=build-folder
readonly LEFTOVER_MINUTES=60
readonly LOADS_A_LIBRARY_OF_ANOTHER_TEAM=tako-model

remove_copies_of_deleted_builds() {
    for copy in "$COPIES"/*/; do
        if [ -f "$copy$BUILD_FILE" ] && [ ! -d "$(cat "$copy$BUILD_FILE")" ]; then
            rm -rf "$copy"
        fi
    done
}

mkdir -p "$COPIES"
chmod 700 "$COPIES"
remove_copies_of_deleted_builds

id=$(printf '%s' "$BUILD" | /usr/bin/shasum -a 256 | cut -c1-16)
readonly COPY="$COPIES/$id"
mkdir -p "$COPY"
printf '%s' "$BUILD" >"$COPY/$BUILD_FILE"
find "$COPY" -maxdepth 1 -name 'new.*' -mmin "+$LEFTOVER_MINUTES" -exec rm -rf {} +

new=$(mktemp -d "$COPY/new.XXXXXX")
trap 'rm -rf "$new"' EXIT
for program in "$@"; do
    cp "$BUILD/$program" "$new/$program"
    protection=(--options runtime)
    if [ "$program" = "$LOADS_A_LIBRARY_OF_ANOTHER_TEAM" ]; then
        protection=()
    fi
    /usr/bin/codesign --force --sign - --identifier "$program" ${protection[@]+"${protection[@]}"} "$new/$program"
    mv -f "$new/$program" "$COPY/$program"
done
echo "$COPY"
