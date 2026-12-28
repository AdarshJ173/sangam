jq -nr 'reduce inputs as $v ({t: 0, by: {}}; .t += 1 | .by[$v.name] |= [(.[0] // 0) + 1, (.[1] // 0) + if $v.yanked then 1 else 0 end])
  | "\(.t) versions of \(.by | length) crates", (.by | to_entries | sort_by([-.value[1], .key])[:10][] | "\(.value[1]) of \(.value[0]) \(.key)")' "$1"
