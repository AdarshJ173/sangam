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
The exception is a JSON file that is one array: its text is walked from start to end on every run, to find where it
can be cut and that it is closed. An unchanged array of 150 MB took about 50 ms, the same records as JSON lines 11 ms.

**Who can read it.** What is kept says as much as the files it came from, so the store's folders and files can be
read by their owner only. The checksums find damage, not intent: whoever can write to a store can make it say
anything. Don't point `SANGAM_CACHE` at a folder that somebody you don't trust can write to.

**Safety.** Files are written under a temporary name and renamed, so several processes can share the
directory. Each has a checksum; a damaged one is ignored. Flows that take under 15 ms, that write
`out[i]`, or whose result is over 64 MB aren't stored. Above 1 GB the oldest results are deleted.
Kept fields and the unpacked text of `.gz` files have stores of their own, of up to 2 GB each, so all of it can take
5 GB of the disk. `sangam cache clear` empties the three.

`sangam --no-cache` turns it off, `sangam cache clear` deletes everything, `--time` says how many chunks
were reused. `tests/cache.rs` compares cached and plain runs through edits, appends, one changed byte,
truncation, twelve processes at once and damaged files.

**Cost.** Hashing and storing add about 10 to 20 ms to the first run over 500 MB.

## Sharing fields between different questions

Stored results answer the same question again. `src/rt/share.rs` is for other questions about the same file:
one agent that asks four things in a row, or many agents on one machine.

Each file has a list of who asked for which fields. While one program is alone on it, nothing more happens. From
the second question on, whoever reads a piece of the file (4 or 8 MB) also reads the fields that the others want,
and keeps every field in a small file of its own, named by the piece's bytes, the field and how it was read.
Later programs load those instead of the source. There is no server, no lock and no waiting: programs start at
different pieces, so they meet each other's work half way, and a piece that two of them read at once is only
read twice.

Safe because the name covers everything the values depend on, each file has a checksum and appears in one step,
and a piece with any error is read plainly so that the error is reported as always. `tests/share.rs` compares
eighteen questions with their answers alone: in order, all at once, after the file grew or changed, and with every
kept file damaged. Records with lists or maps in them don't share, and neither does `lines`.

Measured 2026-12-28 on 4 cores, on a **generated** JSON log of 200 MB in the page cache, each program asking
something different (wall time until the last one ends, best of 3, kept files deleted before each round):

| Programs at once | Alone | Sharing |
|---:|---:|---:|
| 4 | 165 ms | 173 ms |
| 16 | 639 ms | 452 ms |
| 64 | 2,673 ms | 1,068 ms |

One more question on fields that are already kept: about 10 ms instead of 40. So a few programs at once gain
nothing, and the gain grows with their number. The kept fields took 46 MB for four questions. They are deleted, oldest first, above 2 GB.
(This table is from before the next section's changes.)

### Fields nobody has asked for yet

A field is kept without regard to its default: records that lack it are marked, and each program fills in its own
default, or reports the error if it has none. The second question also keeps fields that nobody has named, chosen
from records all over the file: the smallest ones, up to about a third of the file's size. A field already kept
isn't read again. Numbers like `37.75` are kept as whole numbers with a scale when that gives back the same bits.

CSV and logs are read so fast (98 MB in about 8 ms) that keeping their fields only pays for files above 256 MB;
below that nothing is kept. We first kept them always, and 35 questions on that CSV took 2.1 s instead of 0.5.

`experiments/followups` asks 35 questions of one kind, one after another, about two real files and compares every
answer with DuckDB's.
