#!/bin/sh
# Runs every program in the skill and compares what it prints with the saved output.
# `skill/check.sh --save` writes the outputs instead. SANGAM names the compiler to use.
cd "$(dirname "$0")/sangam/examples" || exit 2
S=${SANGAM:-../../../target/release/sangam}
bad=0
one() {
    name=$1; shift
    got=$("$S" run "$name.sgm" "$@" 2>&1; echo "exit $?")
    if [ "$SAVE" ]; then printf '%s\n' "$got" > "$name.out"
    elif [ "$got" = "$(cat "$name.out")" ]; then echo "ok   $name"
    else echo "FAIL $name"; printf '%s\n' "$got" | diff "$name.out" -; bad=1; fi
}
[ "$1" = --save ] && SAVE=1
one json_logs ../data/app.jsonl
one csv_report ../data/orders.csv
one access_log ../data/access.log
one search_source ../data/shop.py TODO
one parse_text ../data/shop.py
one convert ../data/app.jsonl /tmp/sangam-skill.csv
one join_files ../data/names.txt ../data/app.jsonl
"$S" test tests.sgm || bad=1
python3 ../../build.py --check || bad=1
exit $bad
