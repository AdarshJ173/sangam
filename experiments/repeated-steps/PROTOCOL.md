# Is it worth remembering the steps that data agents repeat?

Written on 2026-12-28, before timing anything in the second field and before any replay. Nothing gets built here.

## The question

In 237 gene data runs, 61% of scripts open with the same steps as an earlier script of the same run
([../agent-time/RESULTS.md](../agent-time/RESULTS.md)). From the logs, those steps cost somewhere between 3.7% and 19.2% of the time.
How much is it really, and is it so in another field?

## Mark

**Go only if remembering the repeated steps would save at least 10% of the wait in both fields**, where the wait is
the model's time plus the tools' time. "Save" is what's left after paying to bring the remembered state back.
If the most generous reading of a field is already under 10%, that field has failed and needs no replay.

## Fields

1. **Gene data**: the 237 scbench runs. Their data sits behind `latch://` addresses, which need that company's platform, so it can't
   be fetched here. This field stays an estimate from the logs, and can fail the mark but not pass it alone.
2. **Payments data**: [xorq-labs/bench-dabstep](https://github.com/xorq-labs/bench-dabstep), the *baseline* sessions only: Claude Code
   answering the 450 DABstep questions from raw CSV and JSON files, once with Sonnet and once with Haiku, with the time of
   every event. The data is public (24 MB of payments, a copy in EnvCommons/DABStep), so scripts can be run again.

## Method

- **From the logs, all 900 sessions:** as before, the share of scripts that open with an earlier script's steps, and the most that could cost.
- **Replay, if that isn't already under the mark:** 40 sessions per model, drawn with seed 20261228. Every script runs again, in order, on the real files,
  in the sandbox of `../python/runtime.py` (no network, nothing of ours visible). Each top-level statement is timed.
  *Repeated* means: this statement and all before it, imports left out, opened an earlier script of the same session.
- **Bringing state back:** the variables standing after the repeated steps are pickled, and the time to load them again is charged.
- **Start-up and imports** are reported apart. A kept Python process saves those too, a store on disk doesn't.
- Shares are carried to the wait with the log's own times: (repeated share of script time in the replay) x (script time in the log) / wait.

## Also

What joblib, IncPy, marimo and Jupyter already give an agent that writes separate plain scripts and changes nothing, from their own pages.
