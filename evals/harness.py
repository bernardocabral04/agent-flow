#!/usr/bin/env python3
"""Dry-run eval harness for the seven Role skills (ADR 0037, ticket 33).

Ported from matt-board's `.scratch/skill-refactor/evals/harness.py`. For each
scenario (scenarios/<ID>.json), each arm and each run, it builds the runner
prompt from runner-prompt.md (the arm's inputs + its fixture), runs it in a
tool-less headless session, then grades the output with grader-prompt.md in
a second tool-less Claude session. Every arm's runs are records, committed
under recorded/<arm>/.

Arms:
  baseline  the matt-* skills (installed ~/.claude/skills), on the same fixture
            and rule texts as `new`. matt-board's own recorded runs of the
            ported scenarios ran on its fixtures and texts: they are kept as
            history (recorded/baseline-matt-board/) and never gated.
  new       the Role skills under Claude (harness/claude-t3.md). The gate.
  codex     the Role skills under Codex (`codex exec`, harness/codex-t3.md).
            Recorded, never gated.

Each grade records the hash of the prompt its run was made from (the rendered
runner prompt with the runner's model, flags and system prompt), of its
fixture and inputs, and of each rule it graded (text, `fragile` flag, grader
prompt and model). A grade counts only while all of them still match: a
prompt, fixture or input change makes the arm `stale`, a rule or grader change
`not comparable`, and both fail the gate like an unrun arm. Running an arm
again reruns a stale run and only regrades one whose rules alone changed.

Usage: harness.py baseline|new|codex [--runs N] [--only ID,ID] [--jobs J]
       harness.py report [--write]   (per-assertion pass counts and the gate)
       harness.py check              (validate every scenario; no model call)

Every run that starts a model process goes through `heavy -L -- …` on the
box (at most 4 concurrent model processes: --jobs 4, one process per job).
Headless flags: `--tools "" --strict-mcp-config --system-prompt …`; never
`--setting-sources project` or `disableAllHooks` (they break the Pool's auth).
"""

import argparse
import concurrent.futures as cf
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent  # <repo>/evals
REPO = HERE.parent
PLUGIN_ROOT = "/home/you/.agent-flow/plugin"  # the scenario world's plugin root (fixtures/WORLD.md)
PLUGIN_DIRS = ("skills", "references", "harness", "vendor")
ARMS = ("baseline", "new", "codex")
SYSTEM = "You are a careful assistant. Follow the user's instructions exactly."
CLAUDE_MODEL = os.environ.get("EVAL_CLAUDE_MODEL", "opus")
CODEX_MODEL = os.environ.get("EVAL_CODEX_MODEL", "gpt-6.2-sol")
ORDER = "FRTLN"  # main, room, team-loop/build, lane, then the new scenarios
# Where each arm's runs live: every one is a committed record.
ARM_DIRS = {
    "baseline": HERE / "recorded" / "baseline",
    "new": HERE / "recorded" / "new",
    "codex": HERE / "recorded" / "codex",
    # matt-board's own recorded runs of the ported scenarios, on its fixtures and rule texts:
    # history, shown for retired rules only, never gated.
    "history": HERE / "recorded" / "baseline-matt-board",
}


def scratch_cwd() -> Path:
    """An empty working dir for the model processes: no project CLAUDE.md or AGENTS.md."""
    if os.environ.get("EVAL_CWD"):
        return Path(os.environ["EVAL_CWD"])
    base = os.environ.get("CLAUDE_JOB_DIR")
    return Path(base) / "tmp" / "evalcwd" if base else Path("/var/tmp/agent-flow-evals/cwd")


# --- scenarios -------------------------------------------------------------


def body_after(text: str) -> str:
    """The part of a template below its first '---' line."""
    parts = re.split(r"^---\s*$", text, maxsplit=1, flags=re.M)
    return parts[1].lstrip("\n") if len(parts) == 2 else text


def sort_key(sc_id: str):
    m = re.match(r"([A-Z]+)(\d+)", sc_id)
    head, num = (m.group(1), int(m.group(2))) if m else (sc_id, 0)
    return (ORDER.find(head[0]) if head[0] in ORDER else len(ORDER), head, num)


def load_scenarios(only: str = "") -> list:
    scs = [json.loads(p.read_text()) for p in (HERE / "scenarios").glob("*.json")]
    scs.sort(key=lambda s: sort_key(s["id"]))
    if only:
        keep = set(only.split(","))
        scs = [s for s in scs if s["id"] in keep]
    return scs


def input_path(entry) -> str:
    return entry["path"] if isinstance(entry, dict) else entry


def resolve(rel: str, root: Path = REPO) -> Path:
    return Path(os.path.expanduser(rel)) if rel.startswith("~") or rel.startswith("/") else root / rel


def label(entry) -> str:
    """The path an input shows under: a plugin file at the world's plugin root."""
    if isinstance(entry, dict):
        return entry.get("as", entry["path"])
    if entry.split("/", 1)[0] in PLUGIN_DIRS:
        return f"{PLUGIN_ROOT}/{entry}"
    return entry


def arm_of(sc: dict, arm: str) -> dict:
    """The arm's fixture and inputs; codex defaults to new with the Codex Harness file."""
    arms = sc["arms"]
    if arm == "codex" and "codex" not in arms:
        new = arms["new"]
        swap = {"harness/claude-t3.md": "harness/codex-t3.md"}
        inputs = [swap.get(i, i) if isinstance(i, str) else i for i in new["inputs"]]
        return {"fixture": new["fixture"], "inputs": inputs}
    return arms[arm]


def problems(sc: dict, root: Path = REPO, home_ok: bool = False) -> list:
    """What is wrong with a scenario file, one line each."""
    out = []
    for key in ("id", "role", "skill", "ticket", "title", "origin", "arms", "assertions"):
        if key not in sc:
            out.append(f"{sc.get('id', '?')}: no {key}")
    if out:
        return out
    for arm in ARMS:
        if arm not in sc["arms"] and arm != "codex":
            out.append(f"{sc['id']}: no {arm} arm")
            continue
        a = arm_of(sc, arm)
        for rel in [a.get("fixture", "")] + [input_path(i) for i in a.get("inputs", [])]:
            if not rel:
                out.append(f"{sc['id']} {arm}: no fixture")
            elif rel.startswith("~") and home_ok:
                continue
            elif not resolve(rel, root).exists():
                out.append(f"{sc['id']} {arm}: missing {rel}")
    seen = set()
    for a in sc["assertions"]:
        if a["id"] in seen:
            out.append(f"{sc['id']}: {a['id']} twice")
        seen.add(a["id"])
        if not a.get("rule"):
            out.append(f"{sc['id']}: {a['id']} has no rule")
        if not a["id"].startswith(sc["id"] + "."):
            out.append(f"{sc['id']}: {a['id']} is not this scenario's")
    for r in sc.get("retired", []):
        if r["id"] in seen:
            out.append(f"{sc['id']}: {r['id']} is both live and retired")
        if not r.get("why"):
            out.append(f"{sc['id']}: retired {r['id']} has no why")
    return out


# --- prompts ---------------------------------------------------------------


def runner_prompt(arm: dict, root: Path = REPO) -> str:
    tpl = runner_template()
    inputs = [f"===== INPUT: {label(i)} =====\n{resolve(input_path(i), root).read_text()}" for i in arm["inputs"]]
    fixture = resolve(arm["fixture"], root).read_text()
    return tpl.replace("{INPUTS}", "\n\n".join(inputs)).replace("{FIXTURE}", fixture)


def grader_prompt(sc: dict, output: str) -> str:
    tpl = grader_template()
    asserts = [{"id": a["id"], "text": a["text"], "fragile": a["fragile"]} for a in sc["assertions"]]
    return (
        tpl.replace("{ASSERTIONS}", json.dumps(asserts, indent=1))
        .replace("{OUTPUT}", output)
        .replace("{SCENARIO_ID}", sc["id"])
    )


def parse_grades(text: str) -> dict:
    m = re.search(r"\{.*\}", text, flags=re.S)
    if not m:
        return {"results": [], "unparsed": text[:500]}
    try:
        return json.loads(m.group(0))
    except json.JSONDecodeError:
        return {"results": [], "unparsed": text[:500]}


# --- model processes -------------------------------------------------------


def claude(prompt: str, effort: str) -> dict:
    cmd = [
        "claude", "-p", "--tools", "", "--strict-mcp-config", "--system-prompt", SYSTEM,
        "--no-session-persistence", "--model", CLAUDE_MODEL, "--effort", effort, "--output-format", "json",
    ]
    d = {}
    for _ in range(3):
        p = subprocess.run(cmd, input=prompt, capture_output=True, text=True, cwd=scratch_cwd(), timeout=900)
        try:
            d = json.loads(p.stdout)
        except json.JSONDecodeError:
            d = {"result": "", "is_error": True, "stderr": p.stderr[-500:]}
        if not d.get("is_error") and d.get("result"):
            return d
    return d


def codex(prompt: str, effort: str, out_file: Path) -> dict:
    cmd = [
        "codex", "exec", "-m", CODEX_MODEL, "-c", f'model_reasoning_effort="{effort}"',
        "--sandbox", "read-only", "--skip-git-repo-check", "--ephemeral",
        "-C", str(scratch_cwd()), "-o", str(out_file), "-",
    ]
    d = {}
    for _ in range(3):
        p = subprocess.run(cmd, input=prompt, capture_output=True, text=True, timeout=900)
        text = out_file.read_text() if out_file.exists() else ""
        d = {"result": text, "is_error": p.returncode != 0 or not text, "stderr": p.stderr[-500:]}
        if not d["is_error"]:
            return d
    return d


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()[:12] if path.exists() else "missing"


def text_sha(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()[:12]


def runner_template() -> str:
    return body_after((HERE / "runner-prompt.md").read_text())


def grader_template() -> str:
    return body_after((HERE / "grader-prompt.md").read_text())


def runner_id(arm_name: str) -> str:
    """Who ran a run: the model process, its flags and its system prompt."""
    if arm_name == "codex":
        return f"codex exec -m {CODEX_MODEL} -c model_reasoning_effort=high"
    return f"claude -p --model {CLAUDE_MODEL} --effort high --system-prompt {SYSTEM}"


def grader_id() -> str:
    return f"claude -p --model {CLAUDE_MODEL} --effort medium --system-prompt {SYSTEM}"


def rule_hashes(sc: dict) -> dict:
    """Per assertion, the hash of what its grade depended on: its text and `fragile` flag, the
    grader prompt and the grader's model. A grade counts only for exactly that."""
    grader = text_sha(grader_id() + "\n" + grader_template())
    return {a["id"]: text_sha(f"{grader}\n{a['fragile']}\n{a['text']}") for a in sc["assertions"]}


def current_meta(sc: dict, arm_name: str) -> dict:
    """What the arm's runs depend on now: `prompt` hashes the rendered runner prompt (template,
    inputs, their labels, the fixture) with the runner's model, flags and system prompt;
    `fixture` and `inputs` name each file's hash, to show what changed."""
    arm = arm_of(sc, arm_name)
    try:
        prompt = text_sha(runner_id(arm_name) + "\n" + runner_prompt(arm))
    except OSError:
        prompt = "missing"
    return {
        "fixture": {arm["fixture"]: sha(resolve(arm["fixture"]))},
        "inputs": {input_path(i): sha(resolve(input_path(i))) for i in arm["inputs"]},
        "prompt": prompt,
    }


def fresh(grades: dict, cur: dict) -> bool:
    """Whether a run was made from exactly the prompt, fixture and inputs the arm has now."""
    meta = grades.get("meta", {})
    return all(meta.get(k) == cur.get(k) for k in ("fixture", "inputs", "prompt"))


def head() -> str:
    p = subprocess.run(["git", "-C", str(REPO), "rev-parse", "HEAD"], capture_output=True, text=True)
    return p.stdout.strip()


def grade_output(sc: dict, output: str, old: dict) -> dict:
    """Grade an action list; keep the runner's usage and meta from `old`, stamp the rule hashes.
    Empty on a grader error."""
    g = claude(grader_prompt(sc, output), "medium")
    grades = parse_grades(g.get("result", ""))
    if g.get("is_error") or not grades.get("results"):
        return {}
    for k in ("runner_usage", "runner_cost_usd", "meta"):
        if k in old:
            grades[k] = dict(old[k]) if isinstance(old[k], dict) else old[k]
    grades.setdefault("meta", {})["rules"] = rule_hashes(sc)
    return grades


def one(sc: dict, arm_name: str, run: int, out_dir: Path) -> str:
    """One run: cached while fresh (`fresh`) and graded on the current rules (`rule_hashes`);
    graded again when only a rule text, a `fragile` flag or the grader prompt changed; run again
    when its prompt, fixture or an input changed."""
    out_dir.mkdir(parents=True, exist_ok=True)
    stem = out_dir / f"{sc['id']}-{run}"
    gfile, ofile = stem.with_suffix(".grade.json"), stem.with_suffix(".out.md")
    cur = current_meta(sc, arm_name)
    if gfile.exists() and ofile.exists():
        old = json.loads(gfile.read_text())
        if fresh(old, cur):
            if old.get("meta", {}).get("rules") == rule_hashes(sc):
                return f"{sc['id']}-{run} cached"
            grades = grade_output(sc, ofile.read_text(), old)
            if not grades:
                return f"{sc['id']}-{run} GRADER ERROR: grades kept"
            gfile.write_text(json.dumps(grades, indent=1))
            passed = sum(x.get("verdict") == "PASS" for x in grades["results"])
            return f"{sc['id']}-{run} regraded {passed}/{len(sc['assertions'])}"
    arm = arm_of(sc, arm_name)
    prompt = runner_prompt(arm)
    if arm_name == "codex":
        r = codex(prompt, "high", stem.with_suffix(".last.md"))
        stem.with_suffix(".last.md").unlink(missing_ok=True)
    else:
        r = claude(prompt, "high")
    if r.get("is_error"):
        return f"{sc['id']}-{run} RUNNER ERROR {r.get('stderr', '')[-200:]}"
    ofile.write_text(r.get("result", ""))
    meta = {
        "arm": arm_name,
        "runner": f"codex exec -m {CODEX_MODEL}" if arm_name == "codex" else f"claude -p --model {CLAUDE_MODEL}",
        "head": head(),
        **cur,
    }
    grades = grade_output(sc, r.get("result", ""), {"runner_usage": r.get("usage", {}),
                                                    "runner_cost_usd": r.get("total_cost_usd"), "meta": meta})
    if not grades:
        gfile.unlink(missing_ok=True)
        return f"{sc['id']}-{run} GRADER ERROR: no grade written"
    gfile.write_text(json.dumps(grades, indent=1))
    passed = sum(x.get("verdict") == "PASS" for x in grades["results"])
    return f"{sc['id']}-{run} {passed}/{len(sc['assertions'])}"


# --- the report ------------------------------------------------------------


def run_files(runs_dir: Path, sc_id: str) -> list:
    if not runs_dir.is_dir():
        return []
    return [json.loads(f.read_text()) for f in sorted(runs_dir.glob(f"{sc_id}-*.grade.json"))
            if re.fullmatch(rf"{re.escape(sc_id)}-\d+\.grade\.json", f.name)]


def status(sc: dict, arm_name: str, a_id: str, runs_dir: Path, current=current_meta):
    """(state, passes, runs) of one assertion on one arm. state is `ok`, `not run` (no grade),
    `stale` (a run made from another prompt, fixture or input than the arm has now) or
    `not comparable` (a grade of another text of this rule, or under another grader prompt).
    One such run makes the whole arm's state so. A fresh grade lacking the verdict is a FAIL."""
    files = run_files(runs_dir, sc["id"])
    if not files:
        return ("not run", 0, 0)
    cur = current(sc, arm_name)
    if not all(fresh(g, cur) for g in files):
        return ("stale", 0, 0)
    want = rule_hashes(sc)[a_id]
    if any(g.get("meta", {}).get("rules", {}).get(a_id) != want for g in files):
        return ("not comparable", 0, 0)
    verdicts = [{x.get("id"): x.get("verdict") for x in g.get("results", [])}.get(a_id) for g in files]
    return ("ok", sum(v == "PASS" for v in verdicts), len(files))


FAILING = ("WORSE", "not run", "stale", "not comparable",
           "baseline not run", "baseline stale", "baseline not comparable")


def tally(scs: list, dirs: dict, current=current_meta) -> list:
    """One row per assertion (and per retired rule): its counts per arm and its gate."""
    rows = []
    for sc in scs:
        for a in sc["assertions"]:
            b, nw, cx = (status(sc, arm, a["id"], dirs[arm], current) for arm in ARMS)
            if nw[0] != "ok":
                gate = nw[0]
            elif b[0] != "ok":
                gate = "baseline " + b[0]
            else:
                gate = "ok" if nw[1] * b[2] >= b[1] * nw[2] else "WORSE"
            rows.append({"sc": sc, "id": a["id"], "fragile": a["fragile"], "rule": a.get("rule", ""),
                         "baseline": b[1:], "new": nw[1:], "codex": cx[1:] if cx[0] == "ok" else (0, 0),
                         "codex_state": cx[0], "gate": gate})
        hist = dirs.get("history")
        for r in sc.get("retired", []):
            n = tot = 0
            for g in run_files(hist, sc["id"]) if hist else []:
                res = {x.get("id"): x.get("verdict") for x in g.get("results", [])}
                if r["id"] in res:
                    tot += 1
                    n += res[r["id"]] == "PASS"
            rows.append({"sc": sc, "id": r["id"], "fragile": False, "rule": r["why"], "baseline": (n, tot),
                         "new": (0, 0), "codex": (0, 0), "codex_state": "retired", "gate": "retired"})
    return rows


def fmt(c) -> str:
    return f"{c[0]}/{c[1]}" if c[1] else "—"


def report(write: bool) -> int:
    rows = tally(load_scenarios(), ARM_DIRS)
    lines = [
        "| Assertion | fragile | baseline (matt-*) | new (Claude) | gate | Codex (not gated) |",
        "|---|---|---|---|---|---|",
    ]
    for r in rows:
        if r["gate"] == "retired":
            continue
        tag = {"WORSE": "**WORSE**"}.get(r["gate"], r["gate"])
        if r["gate"] == "ok" and r["baseline"][0] == 0:
            tag += " (unproven on baseline)"
        codex = fmt(r["codex"]) if r["codex_state"] == "ok" else r["codex_state"]
        lines.append(f"| {r['id']} | {'y' if r['fragile'] else ''} | {fmt(r['baseline'])} | {fmt(r['new'])} | {tag} | {codex} |")
    failing = [r for r in rows if r["gate"] in FAILING]
    lines.append("")
    for state in FAILING:
        hit = [r for r in failing if r["gate"] == state]
        if hit:
            lines.append(f"{state.upper()}: " + ", ".join(f"{r['id']} (ticket {r['sc']['ticket']}, {r['sc']['skill']})" for r in hit))
    if not failing:
        lines.append("WORSE: none")
    retired = [r for r in rows if r["gate"] == "retired"]
    if retired:
        lines.append("")
        lines.append("Retired rules (graded only on matt-board's recorded runs, `recorded/baseline-matt-board/`):")
        lines += [f"- {r['id']} ({fmt(r['baseline'])} there): {r['rule']}" for r in retired]
    text = "\n".join(lines)
    print(text)
    if write:
        (HERE / "results-table.md").write_text(text + "\n")
    return 1 if failing else 0


def check() -> int:
    probs = []
    ids = set()
    for sc in load_scenarios():
        if sc.get("id") in ids:
            probs.append(f"{sc.get('id')}: two scenario files")
        ids.add(sc.get("id"))
        probs += problems(sc, REPO, home_ok=False)
    print("\n".join(probs) if probs else f"ok: {len(ids)} scenarios")
    return 1 if probs else 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("arm", choices=[*ARMS, "report", "check"])
    ap.add_argument("--runs", type=int, default=2)
    ap.add_argument("--only", default="")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--write", action="store_true", help="report: also write results-table.md")
    a = ap.parse_args()
    if a.arm == "report":
        return report(a.write)
    if a.arm == "check":
        return check()
    scratch_cwd().mkdir(parents=True, exist_ok=True)
    jobs = [(s, a.arm, r, ARM_DIRS[a.arm]) for s in load_scenarios(a.only) for r in range(1, a.runs + 1)]
    with cf.ThreadPoolExecutor(max_workers=min(a.jobs, 4)) as ex:
        for msg in ex.map(lambda j: one(*j), jobs):
            print(msg, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
