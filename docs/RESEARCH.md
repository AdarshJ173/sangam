# Papers this design rests on

Found through alphaXiv on 2026-12-28 and opened at their own pages; IDs and titles were checked there.
"Rules in" is what we do because of the paper, "rules out" is what we won't do or won't claim.

| Paper | What it found | Rules in | Rules out |
|---|---|---|---|
| **AgentTax: Understanding AI Coding Agents as an Emerged Systems Workload**, [2612.22614](https://arxiv.org/abs/2612.22614) | 2.05 million agent tool calls on a production cluster. Per active day agents scan files 41x as often as people. Claude Code passes inline Python with `-c` in 40% of its Python calls, Codex by standard input in 88%. Every step is a new short-lived process with no memory of the last. | Results that outlive the process, kept on disk. `sangam run -` and `-e` for inline programs. Start-up and compile time count as run time. | A daemon or a REPL as the only way to get reuse: agents don't keep one open. |
| **The Best Programming Language for Tokenmaxxing**, [2607.22807](https://arxiv.org/abs/2607.22807) | Agents spend 1.28-1.69x the tokens in OCaml as in Python, mostly fixing errors. The final source file is only 4.5-8.4% of the tokens spent. | Syntax that looks like languages models already know (Rust and Python). | Terse syntax as a goal. Shrinking the 5% while adding errors makes the 95% worse. We don't claim Sangam saves an agent tokens: unmeasured, and this paper suggests a new language starts at a loss. |
| **Type-Error Ablation and AI Coding Agents**, [2606.01522](https://arxiv.org/abs/2606.01522) | More detail in type errors generally raised repair rates (qwen2.5-coder:14b: 24.6/41.2% untyped to 40.7/63.4% with full detail). 97.9% of type-correct repairs also passed the tests. | Static types. Errors that carry both types, both places and an edit. | Short errors for their own sake. |
| **Frontier Coding Agents Use Metaprogramming to Adapt to Unfamiliar Programming Languages**, [2606.10933](https://arxiv.org/abs/2606.10933) | In strange languages strong agents write Python that generates code. Written advice didn't lift weaker agents; working code did. | A skill file built from programs that run, all of them executed by the test suite. | A skill file of prose rules. |
| **Getting to the Point. Index Sets and Parallelism-Preserving Autodiff for Pointful Array Programming** (Dex), [2104.05372](https://arxiv.org/abs/2104.05372) | The `Accum` effect: state that can only be added to, never read, makes a loop parallel. | The same restriction, extended to maps, `push`, min/max and files. | **Any claim that the merge rule itself is new.** Dex had it in 2021 and Sawzall had a form of it in 2005. |
| **Incremental Live Programming via Shortcut Memoization** (Chordata), [2603.19560](https://arxiv.org/abs/2603.19560) | 13x faster re-execution after edits, for 20x the memory, by recording an interpreter's steps. | Reuse at the size of a chunk of a loop, where the saved result is small. | Recording fine-grained steps. |
| **Incremental Computation with Names** (Nominal Adapton), [1503.07792](https://arxiv.org/abs/1503.07792) and **Fungi**, [1808.07826](https://arxiv.org/abs/1808.07826) | General incremental computation, with programmer-supplied names. | | A claim of general incrementality. A `for` loop in Sangam is simply rerun. |
| **Copy-and-Patch Compilation**, [2011.13127](https://arxiv.org/abs/2011.13127) and **TPDE**, [2505.22610](https://arxiv.org/abs/2505.22610) | Machine code can be generated orders of magnitude faster than with LLVM -O0. | Our own code generator. | A claim that fast compilation is new. |
| **GraftDB: Dynamic Folding of Concurrent Analytical Queries**, [2606.04303](https://arxiv.org/abs/2606.04303) | A query that arrives late joins the hash tables of queries already running: up to 2.17x the throughput at 32 clients, on one core inside one database. | Agents ask overlapping questions of the same data at the same time, so sharing work between them pays. | **Any claim that sharing work between concurrent queries is new.** QPipe (2005), shared scans, SharedDB and others go back twenty years. |
| **TurnCost**, [2610.15093](https://arxiv.org/abs/2610.15093) | 600 coding-agent runs: the number of turns explains 84% of the variance in log cost, the size of tool output 4%. | One program that answers several questions, and errors that carry the fix. | A claim that this saves money: the authors call it an association and part of it is mechanical. |
| **Diluted, Not Removed**, [2612.33685](https://arxiv.org/abs/2612.33685) | 2,199 Claude Code runs. At a quarter of a core local work takes 3.9 to 4.8x as long and the user waits 1.8 to 2.6x as long. Throughput stops growing at about 4 agents per vCPU. | Measuring CPU time and small containers, not only wall time on a whole machine. | Quoting a speed-up of a tool as a speed-up of the agent: the model's wait dilutes it. |

Also relevant, outside arXiv: Incr (OSDI 2026) for shell scripts, IncPy (ISSTA 2011) for Python. See
[PRIOR_ART.md](PRIOR_ART.md).

## What is left to claim

Each ingredient exists somewhere. What we haven't found is one language where a **single checked rule**
gives parallelism, vector code, bit-identical results, automatic memory release and an on-disk cache
key that needs no tracing, in a compiler quick enough to run a program once. That combination, and the
measured result of it, is the contribution to test. If the numbers don't show it, the claim goes.
