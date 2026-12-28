"""Draws the samples, before anything is read. Same seed, same rows.

A: rows of nvidia/Open-SWE-Traces, 6 per harness of v2.0 (row counts from the dataset page, 2026-12-28).
B: 80,000-byte pieces of trace-commons' Claude Code sessions, drawn in proportion to file size, so
   every byte of every session is equally likely.
"""
import json, random, sys

ROWS = {"claudecode": 99400, "minisweagent": 102700, "opencode": 101200, "openhands": 82300, "sweagent": 103600}
PIECE = 80_000


def main(sizes):
    r = random.Random(20261228)
    for h, n in ROWS.items():
        for off in sorted(r.sample(range(n), 6)):
            print("A", "v2.0", h, off)
    files = [json.loads(l) for l in open(sizes)]
    pieces = [(f["path"], i * PIECE) for f in files for i in range(-(-f["size"] // PIECE))]
    print("# B:", len(files), "sessions,", sum(f["size"] for f in files), "bytes,", len(pieces), "pieces")
    for p, off in sorted(r.sample(pieces, 30)):
        print("B", p, off)


main(sys.argv[1])
