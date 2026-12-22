#!/usr/bin/env bash
set -euo pipefail

readonly APP=${1:?Give the path of the development build of tako-app.}

/usr/bin/codesign --force --sign - --options runtime "$APP"
