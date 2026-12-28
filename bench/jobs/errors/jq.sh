jq -nr 'reduce inputs as $r ({t: 0, by: {}}; .t += 1 | if $r.status >= 500 then .by[$r.path] |= {n: ((.n // 0) + 1), w: ([.w // 0, $r.ms] | max)} else . end)
  | "\(.t) requests", (.by | to_entries | sort_by([-.value.n, .key])[:10][] | "\(.value.n) \(.value.w) \(.key)")' "$1" | awk 'NR == 1 { print; next } { printf "%d %.3f %s\n", $1, $2, $3 }'
