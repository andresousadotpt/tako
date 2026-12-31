#!/usr/bin/env bash
set -euo pipefail

readonly BIN=${1:?Give the folder with the release build of tako-app, takod, tako, and the speed examples.}
readonly START_FLAG=${2:---measure-start}
readonly TERMINAL_BIN=${3:?Give the private copy of tako-app, takod, and tako that can open terminals.}
readonly RUNS=10
readonly START_LIMIT_MS=${START_LIMIT_MS:-300}
readonly CLI_LIMIT_MS=100
readonly MEMORY_LIMIT_MB=200
readonly REDACT_LIMIT_MS=2
readonly REDACT_LONG_LIMIT_MS=20
readonly LONG_FILE=docs/tdds/0011-git.md
readonly PALETTE_ROWS_LIMIT_MS=2
readonly FILE_PATHS_LIMIT_MS=${FILE_PATHS_LIMIT_MS:-16}
readonly DIFF_LIMIT_MS=20
readonly NOTES_LIMIT_MS=50
readonly TYPING_LIMIT_MS=${TYPING_LIMIT_MS:-16}
readonly IDLE_SECONDS=5
readonly RUN_TIMEOUT=20
readonly TYPING_TIMEOUT=60
readonly TERMINAL_TIMEOUT=120
readonly NOTES_TIMEOUT=120

work=$(mktemp -d "${TMPDIR:-/tmp}/tako-speed.XXXXXX")
export TAKO_HOME="$work/home"
readonly SAMPLE_FOLDER="$work/sample"
takod_pid=""
app_pid=""
missed=0

stop_all() {
    for pid in "$app_pid" "$takod_pid"; do
        if [ -n "$pid" ]; then
            kill "$pid" 2>/dev/null || true
            wait "$pid" 2>/dev/null || true
        fi
    done
    rm -rf "$work"
}
trap stop_all EXIT

within() {
    perl -e 'alarm shift; exec @ARGV' "$@"
}

with_timeout() {
    within "$RUN_TIMEOUT" "$@"
}

time_ms() {
    perl -MTime::HiRes=time -e '
        my $limit = shift;
        my $started = time;
        my $pid = fork() // die "fork: $!";
        if ($pid == 0) {
            open(STDOUT, ">", "/dev/null");
            alarm $limit;
            exec(@ARGV) or exit 127;
        }
        waitpid($pid, 0);
        exit 1 if $? != 0;
        printf "%.1f\n", (time - $started) * 1000;
    ' "$RUN_TIMEOUT" "$@"
}

median() {
    sort -n | awk '{ values[NR] = $1 } END { middle = int((NR + 1) / 2); if (NR % 2) print values[middle]; else print (values[middle] + values[middle + 1]) / 2 }'
}

is_under() {
    awk -v value="$1" -v limit="$2" 'BEGIN { exit !(value < limit) }'
}

check() {
    local name=$1 unit=$2 limit=$3 values=$4
    local middle
    middle=$(echo "$values" | median)
    echo "$name: $(echo "$values" | paste -sd ' ' -) $unit"
    if is_under "$middle" "$limit"; then
        echo "    pass: median $middle $unit, target < $limit $unit"
    else
        echo "    FAIL: median $middle $unit, target < $limit $unit"
        missed=1
    fi
}

check_typing() {
    local file=$1 name=$2
    local measured middle
    measured=$(within "$TYPING_TIMEOUT" "$BIN/tako-app" --measure-typing "$SAMPLE_FOLDER/$file") || exit 1
    middle=$(echo "$measured" | awk '{ print $1 }')
    echo "Type in $name: $measured"
    if is_under "$middle" "$TYPING_LIMIT_MS"; then
        echo "    pass: median $middle ms, target < $TYPING_LIMIT_MS ms"
    else
        echo "    FAIL: median $middle ms, target < $TYPING_LIMIT_MS ms"
        missed=1
    fi
}

start_takod() {
    local bin=$1
    mkdir -p "$TAKO_HOME" "$SAMPLE_FOLDER"
    echo "open_from_any_app: off" >"$TAKO_HOME/settings.yaml"
    "$bin/takod" &
    takod_pid=$!
    for _ in $(seq 100); do
        [ -S "$TAKO_HOME/takod.sock" ] && return
        sleep 0.05
    done
    echo "takod didn't open its socket in 5 seconds." >&2
    exit 1
}

open_session() {
    with_timeout "$BIN/tako" "$SAMPLE_FOLDER"
}

measure_start() {
    with_timeout "$BIN/tako-app" "$START_FLAG" | awk '{ print $1 }'
}

start_times() {
    measure_start >/dev/null || exit 1
    for _ in $(seq "$RUNS"); do
        measure_start || exit 1
    done
}

check_start() {
    local times
    times=$(start_times)
    if ! is_under "$(echo "$times" | median)" "$START_LIMIT_MS"; then
        echo "Start: too slow the first time: $(echo "$times" | paste -sd ' ' -) ms. Measuring again."
        times=$(start_times)
    fi
    check "Start ($START_FLAG)" ms "$START_LIMIT_MS" "$times"
}

start_app() {
    "$BIN/tako-app" &
    app_pid=$!
    for _ in $(seq 50); do
        if ! open_session | grep -q "No tako app is open"; then
            return
        fi
        sleep 0.1
    done
    echo "The app didn't show the session in 5 seconds." >&2
    exit 1
}

cli_times() {
    for _ in $(seq "$RUNS"); do
        time_ms "$BIN/tako" "$SAMPLE_FOLDER" || exit 1
    done
}

footprint_bytes() {
    footprint -f bytes --noCategories -p "$1" | awk '/phys_footprint:/ { print $2 }'
}

memory_mb() {
    local app takod
    app=$(footprint_bytes "$app_pid") || exit 1
    takod=$(footprint_bytes "$takod_pid") || exit 1
    awk -v app="$app" -v takod="$takod" 'BEGIN { printf "%.1f\n", (app + takod) / 1048576 }'
}

stop_takod() {
    kill "$takod_pid"
    wait "$takod_pid" 2>/dev/null || true
    rm -f "$TAKO_HOME/takod.sock"
    takod_pid=""
}

terminal_speed() {
    within "$TERMINAL_TIMEOUT" "$TERMINAL_BIN/tako-app" --measure-terminal
}

check_terminal() {
    local speed=$1 name=$2 kind=$3
    check "$name" ms "$TYPING_LIMIT_MS" "$(echo "$speed" | awk -v kind="$kind" '$1 == kind { print $2 }')"
    echo "$speed" | awk -v kind="$kind" '$1 == kind { print "    99th percentile " $3 " ms" }'
}

system_protection_is_on() {
    csrutil status | grep -q "status: enabled"
}

check_terminals() {
    local terminal
    start_takod "$TERMINAL_BIN"
    open_session >/dev/null
    terminal=$(terminal_speed) || exit 1
    check_terminal "$terminal" "Key press to screen in a terminal" quiet
    check_terminal "$terminal" "Key press to screen next to a terminal that prints a log" log
    echo "$terminal" | awk '$1 == "attach" { print "Attach to the first frame of a terminal: " $2 " ms, no target" }'
    stop_takod
}

palette_times() {
    echo "$palette" | awk -v list="$1" '$1 == list { print $2 }'
}

redaction=$(with_timeout "$BIN/examples/speed")
check "Redact a 16 KB tool call output, 20 values in the secret store" ms "$REDACT_LIMIT_MS" "$redaction"
redaction=$(with_timeout "$BIN/examples/speed" "$LONG_FILE")
check "Redact a long Markdown file" ms "$REDACT_LONG_LIMIT_MS" "$redaction"
palette=$(with_timeout "$BIN/examples/palette-speed")
check "Rank 1,000 command palette rows" ms "$PALETTE_ROWS_LIMIT_MS" "$(palette_times rows)"
check "Search 256,000 file paths" ms "$FILE_PATHS_LIMIT_MS" "$(palette_times paths)"
diff=$(with_timeout "$BIN/examples/diff-speed")
check "Compare a 10,000-line file" ms "$DIFF_LIMIT_MS" "$diff"
notes=$(within "$NOTES_TIMEOUT" "$BIN/examples/notes-speed")
check "List and search 10,000 notes" ms "$NOTES_LIMIT_MS" "$notes"
if system_protection_is_on; then
    check_terminals
else
    echo "Terminals: not measured, because System Integrity Protection is off on this Mac."
fi
start_takod "$BIN"
open_session >/dev/null
check_start
"$(dirname "$0")/typing-samples.sh" "$SAMPLE_FOLDER"
check_typing lines-1000.rs "1,000 lines of Rust"
check_typing lines-34000.rs "34,000 lines of Rust"
check_typing lines-2000.md "2,000 lines of Markdown"
check_typing one-long-line.rs "one line of 976 KB"
start_app
sleep "$IDLE_SECONDS"
memory=$(memory_mb)
check "Memory of the app and takod, one idle session" MB "$MEMORY_LIMIT_MB" "$memory"
cli=$(cli_times)
check "tako CLI to a session in the open app" ms "$CLI_LIMIT_MS" "$cli"
exit "$missed"
