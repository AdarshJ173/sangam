# Stored results

Running a program again, or after an edit that doesn't touch a `flow` loop, doesn't run the loop again.

**What decides a flow's result.** The merge rule means that a `flow` can only read three things: its own
code, the outside values it captures, and its input. Sangam hashes all three and stores the result under
that name in `~/.cache/sangam` (or `$SANGAM_CACHE`).

- **Code**: the text of the loop, of every function whose name appears in it (and in those), of all
  constants and structs, without comments and layout; the types of the variables around it; and the build
  of the compiler.
- **Captured values**: by content.
- **Input**: a hash per chunk of the file. Chunk boundaries sit on a fixed grid, moved to the next line
  end, so appending never moves one.

**Growing files.** The result is stored twice: after the last chunk, and before it. When a log has grown,
the longest stored prefix is loaded and only the rest is read.

**Unchanged files aren't read at all.** Chunk hashes are kept with the file's device, inode, size,
modification and change times. If all of those match, the hashes are trusted, as `git status` does. A file
that changed within the last two seconds isn't trusted, because another change could leave the same times.

**Safety.** Files are written under a temporary name and renamed, so several processes can share the
directory. Each has a checksum; a damaged one is ignored. Flows that take under 15 ms, that write
`out[i]`, or whose result is over 64 MB aren't stored. Above 1 GB the oldest results are deleted.

`sangam --no-cache` turns it off, `sangam cache clear` deletes everything, `--time` says how many chunks
were reused. `tests/cache.rs` compares cached and plain runs through edits, appends, one changed byte,
truncation, twelve processes at once and damaged files.

**Cost.** Hashing and storing add about 10 to 20 ms to the first run over 500 MB.
