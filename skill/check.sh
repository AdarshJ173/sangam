#!/bin/sh
# Runs every program in the skill and compares what it prints with the saved output.
# `skill/check.sh --save` writes the outputs instead. SANGAM names the compiler to use.
cd "$(dirname "$0")/sangam" || exit 2
S=${SANGAM:-../../target/release/sangam}
bad=0
one() {
    name=$1; shift
    got=$("$S" run "examples/$name.sgm" "$@" 2>&1; echo "exit $?")
    if [ "$SAVE" ]; then case "$got" in *"exit 0") ;; *) echo "FAIL $name"; bad=1;; esac; printf '%s\n' "$got" > "examples/$name.out"
    elif [ "$got" = "$(cat "examples/$name.out")" ]; then echo "ok   $name"
    else echo "FAIL $name"; printf '%s\n' "$got" | diff "examples/$name.out" -; bad=1; fi
}
[ "$1" = --save ] && SAVE=1
one json_logs
one package_json
one log_dates
one csv_report data/orders.csv
one access_log
one last_state
one search_source
one parse_text
one convert
one join_files
one crashes
"$S" test examples/tests.sgm || bad=1
python3 ../build.py --check || bad=1
exit $bad
