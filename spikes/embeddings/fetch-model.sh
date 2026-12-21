#!/usr/bin/env bash
set -euo pipefail

readonly FOLDER=${1:?Give a new, empty folder for the model files.}
readonly REVISION=c25a394dd583836952667c12f008335071b3f43d
readonly SOURCE=https://huggingface.co/onnx-community/Qwen3-Embedding-0.6B-ONNX/resolve/$REVISION

hashes=$(cd "$(dirname "$0")" && pwd)/model.sha256
readonly hashes

mkdir -p "$FOLDER/onnx"
cd "$FOLDER"
awk '{ print $2 }' "$hashes" | while read -r file; do
    curl --fail --silent --show-error --location --retry 3 --output "$file" "$SOURCE/$file"
done
shasum -a 256 --check "$hashes"
