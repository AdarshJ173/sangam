LC_ALL=C grep -rF --exclude='.*' --exclude-dir='.*' 'EXPORT_SYMBOL_GPL(' "$1" | awk -F: '!s[$1]++ { f++ } END { print NR " lines in " f " files" }'
