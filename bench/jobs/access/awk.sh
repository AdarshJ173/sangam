LC_ALL=C awk '{ s[$8]++; b[substr($5, 2)] += $9 } END { for (k in s) print k, s[k]; for (k in b) printf "%s %.0f\n", k, b[k] }' "$1" | LC_ALL=C sort
