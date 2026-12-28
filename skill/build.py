"""Copies the example programs into SKILL.md, under the comments that name them. Run after an edit."""
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parent / "sangam"
old = (root / "SKILL.md").read_text()
new = re.sub(r"<!-- (examples/\w+\.sgm) -->\n(?:```rust\n.*?```\n)?",
             lambda m: f"<!-- {m[1]} -->\n```rust\n{(root / m[1]).read_text()}```\n", old, flags=re.S)
if "--check" in sys.argv:
    sys.exit("SKILL.md differs from its examples: run skill/build.py" if new != old else 0)
(root / "SKILL.md").write_text(new)
