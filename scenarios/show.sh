#!/bin/sh
# Runs every scenario through panic: the error as pasted, the diagnosis, and the
# `panic explain` page for it. Usage: scenarios/show.sh [path/to/panic] | less -R
set -eu
cd "$(dirname "$0")"
panic=${1:-../target/debug/panic}
B=$(printf '\033[1m') D=$(printf '\033[2m') R=$(printf '\033[31m') G=$(printf '\033[32m') C=$(printf '\033[36m') Y=$(printf '\033[33m') N=$(printf '\033[0m')

for file in *.txt; do
  story=$(sed -n 's/^# story: //p' "$file")
  printf '%s━━ %s ━━%s\n%s%s%s\n\n' "$B" "${file%.txt}" "$N" "$D" "$story" "$N"
  printf '%sthe error, as pasted%s\n' "$C" "$N"
  grep -v '^# ' "$file" | sed "s/^/  ${D}│${N} /"
  echo

  out=$(grep -v '^# ' "$file" | "$panic" diagnose - localnet --json)
  printf '%spanic diagnose -%s\n' "$C" "$N"
  echo "$out" | jq -r --arg r "$R" --arg g "$G" --arg y "$Y" --arg d "$D" --arg n "$N" '
    "  \($r)✕ error[\(.error.id)]: \(.error.name)\($n)",
    (select(.error.meaning != "") | "    = note: \(.error.meaning)"),
    (select(.error.account) | "    = account: \(.error.account)"),
    (select(.error.source) | "    = thrown in: \(.error.source)"),
    "    = diagnostic: \(.diagnostic) · confidence \(.confidence) · action \($y)\(.action)\($n)",
    "    \($g)= fix: \(.fix // "-")\($n)",
    (.fix as $f | .notes[] | select(.text as $t | ($f // "") | startswith($t) | not) | "    \($d)= \(.tier): \(.text)\($n)"),
    (select(.explain) | "    = more: \(.explain)")'
  echo

  id=$(echo "$out" | jq -r '.explain // empty' | sed 's/^panic explain //')
  if [ -n "$id" ]; then
    printf '%s$ panic explain %s%s\n' "$C" "$id" "$N"
    "$panic" explain "$id" | sed 's/^/  /'
  else
    printf '%sno explain page for this error yet%s\n' "$D" "$N"
  fi
  echo
done
