#!/bin/sh
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
exec "${TAKO_TEST_GIT:-/usr/bin/git}" "$@"
