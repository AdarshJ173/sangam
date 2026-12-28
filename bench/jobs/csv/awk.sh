LC_ALL=C awk -F, 'NR > 1 { n[$4]++; b[$4] += $6; m[$4] += $7 } END { for (k in n) printf "%s %d %.0f %.2f\n", k, n[k], b[k], m[k] / n[k] }' "$1" | LC_ALL=C sort -k3,3nr -k1,1 | head -n 10
