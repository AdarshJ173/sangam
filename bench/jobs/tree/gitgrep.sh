git -C "$1" grep -cF 'EXPORT_SYMBOL_GPL(' -- . ':(exclude,glob)**/.*' ':(exclude,glob)**/.*/**' | awk -F: '{ n += $NF } END { print n " lines in " NR " files" }'
