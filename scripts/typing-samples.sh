#!/usr/bin/env bash
set -euo pipefail

readonly FOLDER=${1:?Give the folder to write the sample files to.}
readonly BYTES_OF_THE_LONG_LINE=1000000

rust_lines() {
    awk -v lines="$1" 'BEGIN {
        for (line = 1; line <= lines; line += 4) {
            printf "pub fn call_%d(input: &str) -> Result<usize, Error> {\n", line
            printf "    let value = send(\"name\", input, %d);\n", line
            print "    value.parse()"
            print "}"
        }
    }'
}

markdown_lines() {
    awk -v lines="$1" 'BEGIN {
        for (line = 1; line <= lines; line += 4) {
            printf "## Part %d\n\n", line
            print "The **writer** opens `src/net.rs` and reads [the plan](plan.md). Then it writes the code, runs the tests, and says what it changed, so you can read the whole story in one place."
            print ""
        }
    }'
}

one_long_line() {
    awk -v bytes="$1" 'BEGIN {
        while (written < bytes) {
            written += 27
            printf "send(\"name\", first, 12345);"
        }
        print ""
    }'
}

rust_lines 1000 >"$FOLDER/lines-1000.rs"
rust_lines 34000 >"$FOLDER/lines-34000.rs"
markdown_lines 2000 >"$FOLDER/lines-2000.md"
one_long_line "$BYTES_OF_THE_LONG_LINE" >"$FOLDER/one-long-line.rs"
