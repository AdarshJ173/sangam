#!/bin/bash
# setup.sh ID sangam|python|duckdb DATA_DIR [link]: one clean folder for one agent run, under /tmp/agents.
# `link` points at the data instead of copying it. Calls to the language are recorded in /tmp/agents-log/ID.
here=$(cd "$(dirname "$0")" && pwd); id=$1; lang=$2; data=$3
W=/tmp/agents/$id; L=/tmp/agents-log/$id
[ -e "$W" ] && { echo "$W exists"; exit 1; }
mkdir -p "$W/bin" "$W/out" "$L"; if [ "$4" = link ]; then ln -s "$data" "$W/data"; else cp -r "$data" "$W/data"; fi; cp "$here/logged" "$W/bin/logged"
case $lang in
    sangam) ln -s logged "$W/bin/sangam"; real=/tmp/agents-bin/sangam; cp "$here/../../skill/sangam/SKILL.md" "$W/SKILL.md";;
    python) ln -s logged "$W/bin/python3"; real=$(command -v python3);;
    duckdb) ln -s logged "$W/bin/duckdb"; real=$(command -v duckdb); r=${id#r}; g="$here/round${r%%-*}/duckdb-guide/SKILL.md"; [ -f "$g" ] && cp "$g" "$W/SKILL.md";;
esac
# Sangam stores results between runs: each agent gets a store of its own, empty at the start.
printf 'AGENT_LOG=%s\nAGENT_REAL=%s\nexport SANGAM_CACHE=%s\n' "$L" "$real" "$W/.store" > "$W/bin/env"
echo "$W"
