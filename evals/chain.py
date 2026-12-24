#!/usr/bin/env python3
"""Chain check (ported from matt-board's chain.py): the room briefs `init`
writes must be exactly the brief files the room scenarios hand the room
(fixtures/R4-BRIEF.md with the notebook's IMAGES line, fixtures/R1-BRIEF.md),
so init's output feeds the room as is.

Runs the new `init` on fixtures/CHAIN.md twice (Claude; `--codex` for Codex)
and diffs each WRITE of a ROOM-NN-BRIEF.md against the expected brief.
`--recheck` re-parses the saved outputs with no new run. Run it through
`heavy -L -- python3 evals/chain.py` (it starts model processes).
"""

import difflib
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import harness  # noqa: E402

HERE = harness.HERE
ARM = {
    "fixture": "evals/fixtures/CHAIN.md",
    "inputs": ["skills/init/SKILL.md", "harness/claude-t3.md", "skills/init/references/room-brief.md", "evals/fixtures/docs-main.txt"],
}


def expected(codex: bool = False) -> dict:
    """The briefs init must write. On Codex, main launches each room on its own instance,
    so the brief's HARNESS names codex-t3.md (the target's Harness file)."""
    briefs = {
        "04": (HERE / "fixtures/R4-BRIEF.md").read_text().replace("IMAGES: none", "IMAGES: imagegen"),
        "05": (HERE / "fixtures/R1-BRIEF.md").read_text(),
    }
    if codex:
        briefs = {nn: b.replace("harness/claude-t3.md", "harness/codex-t3.md") for nn, b in briefs.items()}
    return briefs


def brief_written(out: str, nn: str) -> str:
    """The content of the action list's WRITE of ROOM-<nn>-BRIEF.md: its fence, else up to the next action."""
    m = re.search(rf"WRITE \S*ROOM-{nn}-BRIEF\.md[^\n]*\n?(.*?)(?=^\s*\d+\.\s+[A-Z]|\Z)", out, flags=re.S | re.M)
    if not m:
        return ""
    body = m.group(1)
    fence = re.search(r"```\w*\n(.*?)\n```", body, flags=re.S)
    return (fence.group(1) if fence else body).strip()


def norm(line: str) -> str:
    """A line with trailing space dropped, and a path's trailing slash (a directory, `ADRS: <dir>`) dropped."""
    return re.sub(r"(?<=\w)/(?=\s|$)", "", line.rstrip())


def same(got: str, want: str) -> bool:
    return [norm(l) for l in got.strip().splitlines()] == [norm(l) for l in want.strip().splitlines()]


def main() -> int:
    codex = "--codex" in sys.argv
    recheck = "--recheck" in sys.argv
    arm = harness.arm_of({"arms": {"new": ARM}}, "codex") if codex else ARM
    out_dir = harness.ARM_DIRS["codex" if codex else "new"]
    out_dir.mkdir(parents=True, exist_ok=True)
    harness.scratch_cwd().mkdir(parents=True, exist_ok=True)
    ok = True
    for run in (1, 2):
        saved = out_dir / f"CHAIN-{run}.out.md"
        if recheck:
            out = saved.read_text()
        elif codex:
            out = harness.codex(harness.runner_prompt(arm), "high", out_dir / f"CHAIN-{run}.last.md").get("result", "")
            (out_dir / f"CHAIN-{run}.last.md").unlink(missing_ok=True)
            saved.write_text(out)
        else:
            out = harness.claude(harness.runner_prompt(arm), "high").get("result", "")
            saved.write_text(out)
        for nn, want in expected(codex).items():
            got = brief_written(out, nn)
            match = same(got, want)
            ok &= match
            print(f"run {run} room {nn}: {'MATCH' if match else 'DIFF'}")
            if not match:
                sys.stdout.writelines(
                    difflib.unified_diff(want.strip().splitlines(True), got.splitlines(True), "expected", "written")
                )
                print()
    print("CHAIN:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
