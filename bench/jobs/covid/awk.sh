LC_ALL=C awk -F, 'NR == 1 { for (i = 1; i <= NF; i++) at[$i] = i; p = at["location"]; c = at["new_cases"]; d = at["new_deaths"]; next }
  { s[$p] += $c; if ($d + 0 > w[$p] + 0) w[$p] = $d } END { for (k in s) printf "%.0f %.0f %s\n", s[k], w[k], k }' "$1" | LC_ALL=C sort -k1,1nr -k3 | head -n 10
