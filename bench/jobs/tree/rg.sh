rg --no-ignore --hidden -g '!.git' -cF 'EXPORT_SYMBOL_GPL(' "$1" | awk -F: '{ n += $NF } END { print n " lines in " NR " files" }'
