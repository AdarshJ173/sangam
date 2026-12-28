#!/bin/bash
# setup.sh ID sangam|python DATA_DIR: one clean folder for one agent run, under /tmp/agents.
# Calls to the language are recorded in /tmp/agents-log/ID.
here=$(cd "$(dirname "$0")" && pwd); id=$1; lang=$2; data=$3
W=/tmp/agents/$id; L=/tmp/agents-log/$id
[ -e "$W" ] && { echo "$W exists"; exit 1; }
mkdir -p "$W/bin" "$L"; cp -r "$data" "$W/data"; cp "$here/logged" "$W/bin/logged"
case $lang in
    sangam) ln -s logged "$W/bin/sangam"; real=/tmp/agents-bin/sangam; cp "$here/../../skill/sangam/SKILL.md" "$W/SKILL.md";;
    python) ln -s logged "$W/bin/python3"; real=$(command -v python3);;
esac
printf 'AGENT_LOG=%s\nAGENT_REAL=%s\n' "$L" "$real" > "$W/bin/env"
echo "$W"
