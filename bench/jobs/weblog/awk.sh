LC_ALL=C awk '{ s[$9]++; if ($9 == 404) p[$7]++ } END { for (k in s) print k, s[k] | "sort"; close("sort"); for (k in p) print p[k], k | "sort -k1,1nr -k2 | head -n 10" }' "$1"
