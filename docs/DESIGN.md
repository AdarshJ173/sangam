# Sangam: design

## What it is for (changed 2026-12-28)

**Answering questions over big raw files: JSON logs, CSV, text logs, source trees, gzipped or not.** For
agents, and for the people who work with them.

It started as a language for any small program an agent writes. Two measurements ended that:

- 5,209 scripts from 540 published agent runs: if every one that could fit took no time at all, the user
  would wait under 0.5% less ([RESULTS](../experiments/python/RESULTS.md)). They are already short.
- Agents given both languages on small files got 35 of 36 right in Sangam and 34 of 36 in Python, and took
  nearly twice as long in Sangam, because they wrote twice as much
  ([round 2](../experiments/agents/round2/README.md)).

So speed only counts where the read itself takes seconds, and there the program must also be short and must not
fall over on real data. That sets the order of work: messy files first, then several questions on one read,
then shorter programs. Anything in the language that doesn't serve this waits.

## The thesis

The program an agent writes most often is run once, looked at, edited, and run again. What matters is
the whole loop: **compile + run + run again after an edit or after the data grows**.

Sangam attacks all of it with one rule:

> **A `flow` loop may touch the world outside it only by merging into it.**

Merging means `+=`, `max=`, `min=`, `|=`, `&=`, `push`, the same through a map or array entry, or
writing `out[i]` where `i` is the loop's own index. Reading a variable that the loop merges into is a
compile error, with a suggested fix.

```
flow r in json(log, Req) {
    if r.status >= 500 {
        errors += 1
        by_path[r.path] += 1
    }
}
```

It reads as an ordinary loop. Because of the rule, the compiler knows, without annotations or tracing:

1. **Parallel.** Iterations can't see each other, so chunks go to all cores.
2. **Vectorised.** Numeric bodies run in 8 lanes with masks, branches and inner loops included.
3. **Deterministic.** Chunks have fixed sizes and merge in order, so results are the same bit for bit on
   1 core or 64, floating-point sums and map order included.
4. **Resumable.** A chunk's result depends only on the loop's code, the values it captures and the
   chunk's bytes. That triple is a sound cache key. Edit something after the loop and the loop is not
   run again. Append to the log and only the new chunk is read.
5. **No memory management.** Nothing an iteration allocates can escape except through a merge, so its
   memory is freed in one step. There is no collector and no ownership to annotate.

## The rest of the language

Small enough to learn from one page, because no model has been trained on it.

- `int` (64-bit, traps on overflow), `float`, `bool`, `str`, `[T]`, `{K: V}`, `struct`.
- **Everything is a value.** `var b = a` never aliases `a`. Function arguments can't be modified unless
  the parameter says `mut`.
- `let` can't change, `var` can.
- Out-of-range indexes, overflow, an int division by zero, a missing JSON field: all stop the program with a
  position and the values involved. There is no undefined behaviour and no null.
- **Declared access.** `fn main(log: str) reads log writes "out.csv"`. Anything else is refused at run
  time, and `sangam plan` prints the list before you run. The language has no network or process calls.
- **What an agent writes should run.** Every rejected program costs a turn, seconds where running takes
  milliseconds. So a type is only needed where it can't be found from use, and a Python habit with one clear
  meaning is accepted. On 2026-12-28 we wrote 25 small programs with Python habits: 21 were rejected, and one
  gave a wrong answer in silence, because `errors / total` dropped the fraction. So `/` now gives a float, except
  where only an int makes sense (`xs[n / 2]`), and an int becomes a float beside one. The cost: ints above 2^53
  lose digits there, as in Python and JavaScript.
- Errors are JSON on request, with the exact edit that fixes them; `sangam fix` applies it.

## Implementation choices

- The compiler goes from source to x86-64 machine code in memory, with its own SSA form, register
  allocator and encoder. No LLVM: for a program that runs once, LLVM's time is part of the run.
- Any x86-64 processor will do; AVX2 and AVX-512 are used where they are. Vector code needs AVX-512. Without it the same loops run in scalar code and give the same bits.
- When vector code meets something unusual (an overflow, a bad index) it abandons the chunk and the
  scalar version reruns it, which reports the exact error. That's safe because a chunk commits its
  merges only at the end.
- Each thread allocates from a reserved address range by moving a pointer. Freeing is moving it back.

## How we would know the thesis is wrong

Measured on one machine against the strongest baselines we can build, all in `bench/`:

- **Time to answer** (compile + run) must beat compiled languages on one-shot jobs *and* the best
  special-purpose tool for the job, not only Python and jq.
- **Run time alone** will be compared with optimised Rust and C, multi-threaded where that is the fair
  comparison. We expect to lose some of these, mostly scalar code where LLVM is simply better.
- **Rerun after an edit** and **after an append** must be several times faster than a full run.

Losses are published in the same table as wins.
