git -C "$1" grep -cF 'EXPORT_SYMBOL_GPL(' | awk -F: '{ n += $NF } END { print n " lines in " NR " files" }'
