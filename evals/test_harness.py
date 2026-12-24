"""Tests of the eval harness's own logic: no model is called.

Run: python3 -m unittest discover -s evals -p 'test_*.py'
"""

import json
import tempfile
import unittest
from pathlib import Path

import harness


def scenario(**over):
    sc = {
        "id": "X1",
        "role": "lane",
        "skill": "lane",
        "ticket": "32",
        "title": "t",
        "origin": "new",
        "arms": {
            "baseline": {"fixture": "evals/fixtures/X1.md", "inputs": ["~/.claude/skills/matt-lane/SKILL.md"]},
            "new": {"fixture": "evals/fixtures/X1.md", "inputs": ["skills/lane/SKILL.md", "harness/claude-t3.md"]},
        },
        "assertions": [{"id": "X1.a", "text": "does a", "fragile": True, "rule": "lane: a"}],
    }
    sc.update(over)
    return sc


def grade(results):
    return {"results": [{"id": i, "verdict": v} for i, v in results]}


class InputLabels(unittest.TestCase):
    def test_a_plugin_file_shows_at_the_plugin_root(self):
        self.assertEqual(harness.label("skills/lane/SKILL.md"), "/home/you/.agent-flow/plugin/skills/lane/SKILL.md")
        self.assertEqual(harness.label("references/gates.md"), "/home/you/.agent-flow/plugin/references/gates.md")
        self.assertEqual(harness.label("harness/codex-t3.md"), "/home/you/.agent-flow/plugin/harness/codex-t3.md")

    def test_a_fixture_keeps_its_name(self):
        self.assertEqual(harness.label("evals/fixtures/docs-main.txt"), "evals/fixtures/docs-main.txt")

    def test_a_baseline_skill_keeps_its_home_path(self):
        self.assertEqual(harness.label("~/.claude/skills/matt-lane/SKILL.md"), "~/.claude/skills/matt-lane/SKILL.md")

    def test_a_brief_shows_at_the_path_its_scenario_gives(self):
        self.assertEqual(
            harness.label({"path": "evals/fixtures/L2-BRIEF.md", "as": "/home/you/x/LANE-02-BRIEF.md"}),
            "/home/you/x/LANE-02-BRIEF.md",
        )


class Arms(unittest.TestCase):
    def test_codex_swaps_the_claude_harness_file(self):
        arm = harness.arm_of(scenario(), "codex")
        self.assertEqual(arm["inputs"], ["skills/lane/SKILL.md", "harness/codex-t3.md"])
        self.assertEqual(arm["fixture"], "evals/fixtures/X1.md")

    def test_codex_takes_an_override_whole(self):
        sc = scenario()
        sc["arms"]["codex"] = {"fixture": "evals/fixtures/X1-codex.md", "inputs": ["skills/lane/SKILL.md"]}
        self.assertEqual(harness.arm_of(sc, "codex")["fixture"], "evals/fixtures/X1-codex.md")


class Validation(unittest.TestCase):
    def test_a_good_scenario_has_no_problem(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            for p in ("evals/fixtures/X1.md", "skills/lane/SKILL.md", "harness/claude-t3.md", "harness/codex-t3.md"):
                (root / p).parent.mkdir(parents=True, exist_ok=True)
                (root / p).write_text("x")
            self.assertEqual(harness.problems(scenario(), root, home_ok=True), [])

    def test_a_missing_input_and_a_doubled_id_are_problems(self):
        sc = scenario(assertions=[{"id": "X1.a", "text": "a", "fragile": True, "rule": "r"}] * 2)
        with tempfile.TemporaryDirectory() as d:
            probs = harness.problems(sc, Path(d), home_ok=True)
        self.assertTrue(any("X1.a twice" in p for p in probs), probs)
        self.assertTrue(any("skills/lane/SKILL.md" in p for p in probs), probs)

    def test_an_assertion_needs_its_rule(self):
        sc = scenario(assertions=[{"id": "X1.a", "text": "a", "fragile": True}])
        with tempfile.TemporaryDirectory() as d:
            probs = harness.problems(sc, Path(d), home_ok=True)
        self.assertTrue(any("X1.a has no rule" in p for p in probs), probs)


class Grades(unittest.TestCase):
    def test_the_json_is_found_inside_a_fence(self):
        text = 'Here:\n```json\n{"scenario": "X1", "results": [{"id": "X1.a", "verdict": "PASS"}]}\n```'
        self.assertEqual(harness.parse_grades(text)["results"][0]["verdict"], "PASS")

    def test_unparsable_text_is_kept(self):
        self.assertIn("unparsed", harness.parse_grades("no json here"))


CUR = {"fixture": {"f": "f1"}, "inputs": {"i": "i1"}}
STALE = {"fixture": {"f": "f0"}, "inputs": {"i": "i1"}}


def g(results, sc=None, meta=CUR, rules=None):
    """A grade file: its verdicts, the hashes it ran on, and the rule texts it graded."""
    sc = sc or scenario()
    out = grade(results)
    out["meta"] = {**meta, "rules": rules if rules is not None else harness.rule_hashes(sc)}
    return out


def write_runs(base, runs):
    for arm, files in runs.items():
        (base / arm).mkdir(parents=True, exist_ok=True)
        for name, content in files.items():
            (base / arm / name).write_text(json.dumps(content))


class Gate(unittest.TestCase):
    def rows(self, sc, runs):
        with tempfile.TemporaryDirectory() as d:
            base = Path(d)
            write_runs(base, runs)
            dirs = {arm: base / arm for arm in (*harness.ARMS, "history")}
            return harness.tally([sc], dirs, current=lambda sc, arm: CUR)

    def test_fewer_passes_than_the_baseline_is_worse(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")]), "X1-2.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")]), "X1-2.grade.json": g([("X1.a", "FAIL")])},
        })
        self.assertEqual(rows[0]["gate"], "WORSE")
        self.assertEqual((rows[0]["baseline"], rows[0]["new"]), ((2, 2), (1, 2)))

    def test_as_many_passes_is_ok_and_codex_is_never_gated(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "codex": {"X1-1.grade.json": g([("X1.a", "FAIL")])},
        })
        self.assertEqual(rows[0]["gate"], "ok")
        self.assertEqual(rows[0]["codex"], (0, 1))

    def test_a_baseline_with_no_run_fails_as_not_run(self):
        rows = self.rows(scenario(), {"new": {"X1-1.grade.json": g([("X1.a", "PASS")])}})
        self.assertEqual(rows[0]["gate"], "baseline not run")

    def test_a_rule_with_no_new_run_is_not_run(self):
        rows = self.rows(scenario(), {"baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])}})
        self.assertEqual(rows[0]["gate"], "not run")

    def test_a_grade_on_another_fixture_or_input_is_stale(self):
        other_input = {"fixture": {"f": "f1"}, "inputs": {"i": "i0"}}
        for meta in (STALE, other_input):
            rows = self.rows(scenario(), {
                "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
                "new": {"X1-1.grade.json": g([("X1.a", "PASS")], meta=meta)},
            })
            self.assertEqual(rows[0]["gate"], "stale")

    def test_one_stale_run_beside_a_fresh_one_fails_as_stale(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")]), "X1-2.grade.json": g([("X1.a", "PASS")], meta=STALE)},
        })
        self.assertEqual(rows[0]["gate"], "stale")

    def test_one_run_graded_on_another_rule_text_fails_as_not_comparable(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")]), "X1-2.grade.json": g([("X1.a", "PASS")], rules={"X1.a": "old"})},
        })
        self.assertEqual(rows[0]["gate"], "not comparable")

    def test_a_rule_whose_fragile_flag_changed_is_not_comparable(self):
        graded = g([("X1.a", "PASS")])
        sc = scenario(assertions=[{"id": "X1.a", "text": "does a", "fragile": False, "rule": "lane: a"}])
        rows = self.rows(sc, {"baseline": {"X1-1.grade.json": g([("X1.a", "PASS")], sc=sc)},
                              "new": {"X1-1.grade.json": graded}})
        self.assertEqual(rows[0]["gate"], "not comparable")

    def test_a_stale_baseline_fails_too(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")], meta=STALE)},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")])},
        })
        self.assertEqual(rows[0]["gate"], "baseline stale")

    def test_a_grade_of_another_rule_text_is_not_comparable(self):
        old_text = {"X1.a": harness.text_sha("an older text of the rule")}
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")], rules=old_text)},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")])},
        })
        self.assertEqual(rows[0]["gate"], "baseline not comparable")

    def test_a_grade_under_another_grader_prompt_is_not_comparable(self):
        graded = g([("X1.a", "PASS")])
        saved = harness.grader_template
        harness.grader_template = lambda: "a rewritten grader prompt"
        try:
            rows = self.rows(scenario(), {
                "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
                "new": {"X1-1.grade.json": graded},
            })
        finally:
            harness.grader_template = saved
        self.assertEqual(rows[0]["gate"], "not comparable")

    def test_a_grade_with_no_rule_hashes_is_not_comparable(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")], rules={})},
        })
        self.assertEqual(rows[0]["gate"], "not comparable")

    def test_a_missing_verdict_on_a_fresh_grade_is_a_fail(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.z", "PASS")])},
        })
        self.assertEqual((rows[0]["new"], rows[0]["gate"]), ((0, 1), "WORSE"))

    def test_unequal_run_counts_compare_rates(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")]), "X1-2.grade.json": g([("X1.a", "FAIL")])},
        })
        self.assertEqual(rows[0]["gate"], "WORSE")

    def test_another_scenario_s_runs_never_count(self):
        rows = self.rows(scenario(), {
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")]), "X10-1.grade.json": g([("X1.a", "FAIL")])},
        })
        self.assertEqual(rows[0]["new"], (1, 1))

    def test_a_retired_rule_shows_its_history_and_is_never_gated(self):
        sc = scenario(retired=[{"id": "X1.z", "why": "ADR 0099 dropped it"}])
        rows = self.rows(sc, {"history": {"X1-1.grade.json": grade([("X1.z", "PASS")])},
                              "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
                              "new": {"X1-1.grade.json": g([("X1.a", "PASS")])}})
        retired = [r for r in rows if r["id"] == "X1.z"][0]
        self.assertEqual((retired["gate"], retired["baseline"]), ("retired", (1, 1)))


class Freshness(unittest.TestCase):
    """A run's prompt hash covers everything the runner was sent: the rendered prompt (template,
    inputs, their labels, the fixture), the system prompt, the model and the effort."""

    def setUp(self):
        self.sc = harness.load_scenarios(only="L2")[0]

    def test_the_same_run_has_the_same_hash(self):
        self.assertEqual(harness.current_meta(self.sc, "new"), harness.current_meta(self.sc, "new"))

    def test_the_runner_template_the_model_and_an_input_s_label_each_change_the_hash(self):
        base = harness.current_meta(self.sc, "new")["prompt"]
        saved = (harness.runner_template, harness.CLAUDE_MODEL)
        try:
            harness.runner_template = lambda: "another runner prompt {INPUTS} {FIXTURE}"
            self.assertNotEqual(harness.current_meta(self.sc, "new")["prompt"], base)
            harness.runner_template = saved[0]
            harness.CLAUDE_MODEL = "another-model"
            self.assertNotEqual(harness.current_meta(self.sc, "new")["prompt"], base)
        finally:
            harness.runner_template, harness.CLAUDE_MODEL = saved
        relabelled = json.loads(json.dumps(self.sc))
        for i in relabelled["arms"]["new"]["inputs"]:
            if isinstance(i, dict):
                i["as"] = "/elsewhere/BRIEF.md"
        self.assertNotEqual(harness.current_meta(relabelled, "new")["prompt"], base)

    def test_a_missing_input_is_named_missing(self):
        broken = json.loads(json.dumps(self.sc))
        broken["arms"]["new"]["inputs"].append("evals/fixtures/no-such-file.md")
        self.assertEqual(harness.current_meta(broken, "new")["prompt"], "missing")

    def test_a_run_from_another_prompt_is_stale(self):
        cur = {**CUR, "prompt": "p1"}
        self.assertTrue(harness.fresh({"meta": {**CUR, "prompt": "p1"}}, cur))
        self.assertFalse(harness.fresh({"meta": {**CUR, "prompt": "p0"}}, cur))
        self.assertFalse(harness.fresh({"meta": dict(CUR)}, cur))


class Report(unittest.TestCase):
    def run_report(self, runs):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as d:
            base = Path(d)
            write_runs(base, runs)
            saved = (harness.load_scenarios, harness.ARM_DIRS)
            harness.load_scenarios = lambda only="": [scenario()]
            harness.ARM_DIRS = {arm: base / arm for arm in (*harness.ARMS, "history")}
            try:
                # tally's default `current` was bound at definition; report passes none, so patch tally's default
                orig = harness.tally
                harness.tally = lambda scs, dirs, current=None: orig(scs, dirs, current=lambda sc, arm: CUR)
                with contextlib.redirect_stdout(io.StringIO()):
                    return harness.report(write=False)
            finally:
                harness.tally = orig
                harness.load_scenarios, harness.ARM_DIRS = saved

    def test_the_gate_fails_on_a_worse_rule(self):
        self.assertEqual(self.run_report({
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "FAIL")])},
        }), 1)

    def test_the_gate_passes_when_no_rule_is_worse_whatever_codex_does(self):
        self.assertEqual(self.run_report({
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "codex": {"X1-1.grade.json": g([("X1.a", "FAIL")], meta=STALE)},
        }), 0)

    def test_the_gate_fails_while_a_baseline_is_not_run(self):
        self.assertEqual(self.run_report({"new": {"X1-1.grade.json": g([("X1.a", "PASS")])}}), 1)

    def test_the_gate_fails_on_a_stale_or_not_comparable_grade(self):
        self.assertEqual(self.run_report({
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")], rules={})},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")])},
        }), 1)
        self.assertEqual(self.run_report({
            "baseline": {"X1-1.grade.json": g([("X1.a", "PASS")])},
            "new": {"X1-1.grade.json": g([("X1.a", "PASS")], meta=STALE)},
        }), 1)


class OneRun(unittest.TestCase):
    """one(): cached while fresh, regraded when only a rule text changed, rerun when stale."""

    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.dir = Path(self.d.name)
        self.calls = []
        self.saved = (harness.claude, harness.current_meta, harness.runner_prompt, harness.head)

        def fake_claude(prompt, effort):
            self.calls.append(effort)
            if effort == "high":
                return {"result": "1. END TURN — x", "usage": {"input_tokens": 1}}
            return {"result": json.dumps(grade([("X1.a", "PASS")]))}
        harness.claude = fake_claude
        harness.current_meta = lambda sc, arm: CUR
        harness.runner_prompt = lambda arm, root=None: "prompt"
        harness.head = lambda: "abc"

    def tearDown(self):
        harness.claude, harness.current_meta, harness.runner_prompt, harness.head = self.saved
        self.d.cleanup()

    def put(self, grades):
        (self.dir / "X1-1.out.md").write_text("1. END TURN — x")
        (self.dir / "X1-1.grade.json").write_text(json.dumps(grades))

    def test_a_fresh_run_is_cached(self):
        self.put(g([("X1.a", "PASS")]))
        self.assertIn("cached", harness.one(scenario(), "new", 1, self.dir))
        self.assertEqual(self.calls, [])

    def test_a_changed_rule_text_is_regraded_not_rerun(self):
        self.put(g([("X1.a", "FAIL")], rules={"X1.a": "old"}))
        msg = harness.one(scenario(), "new", 1, self.dir)
        self.assertIn("regraded", msg)
        self.assertEqual(self.calls, ["medium"])
        saved = json.loads((self.dir / "X1-1.grade.json").read_text())
        self.assertEqual(saved["meta"]["rules"], harness.rule_hashes(scenario()))
        self.assertEqual(saved["meta"]["fixture"], CUR["fixture"])

    def test_a_stale_run_is_run_again_and_stamped(self):
        self.put(g([("X1.a", "FAIL")], meta=STALE))
        harness.one(scenario(), "new", 1, self.dir)
        self.assertEqual(self.calls, ["high", "medium"])
        saved = json.loads((self.dir / "X1-1.grade.json").read_text())
        self.assertEqual((saved["meta"]["fixture"], saved["meta"]["inputs"]), (CUR["fixture"], CUR["inputs"]))
        self.assertEqual(saved["meta"]["rules"], harness.rule_hashes(scenario()))

    def test_a_grader_error_on_a_regrade_keeps_the_old_grades(self):
        old = g([("X1.a", "FAIL")], rules={"X1.a": "old"})
        self.put(old)
        harness.claude = lambda prompt, effort: {"result": "", "is_error": True}
        self.assertIn("GRADER ERROR", harness.one(scenario(), "new", 1, self.dir))
        self.assertEqual(json.loads((self.dir / "X1-1.grade.json").read_text()), old)


class Prompts(unittest.TestCase):
    def test_the_runner_prompt_holds_each_input_under_its_label_then_the_fixture(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "skills/lane").mkdir(parents=True)
            (root / "skills/lane/SKILL.md").write_text("LANE SKILL")
            (root / "evals/fixtures").mkdir(parents=True)
            (root / "evals/fixtures/X1.md").write_text("THE SITUATION")
            arm = {"fixture": "evals/fixtures/X1.md", "inputs": ["skills/lane/SKILL.md"]}
            p = harness.runner_prompt(arm, root)
        self.assertIn("===== INPUT: /home/you/.agent-flow/plugin/skills/lane/SKILL.md =====\nLANE SKILL", p)
        self.assertIn("THE SITUATION", p)
        self.assertNotIn("{INPUTS}", p)
        self.assertNotIn("{FIXTURE}", p)

    def test_the_grader_prompt_holds_the_assertions_and_the_output(self):
        p = harness.grader_prompt(scenario(), "1. END TURN — done")
        self.assertIn('"X1.a"', p)
        self.assertIn("1. END TURN — done", p)
        self.assertNotIn('"rule"', p)


class Chain(unittest.TestCase):
    def test_a_fenced_write_is_found(self):
        import chain
        out = "1. READ x\n2. WRITE /a/.scratch/s/ROOM-04-BRIEF.md — the brief\n```\nline one\nline two\n```\n3. LAUNCH tool=delegate_task"
        self.assertEqual(chain.brief_written(out, "04"), "line one\nline two")

    def test_an_unfenced_write_runs_to_the_next_action(self):
        import chain
        out = "2. WRITE /a/ROOM-05-BRIEF.md —\nline one\nline two\n3. LAUNCH tool=delegate_task"
        self.assertEqual(chain.brief_written(out, "05"), "line one\nline two")

    def test_no_write_is_empty(self):
        import chain
        self.assertEqual(chain.brief_written("1. READ x", "04"), "")

    def test_same_ignores_trailing_space(self):
        import chain
        self.assertTrue(chain.same("a \nb", "a\nb\n"))
        self.assertFalse(chain.same("a\nb", "a\nc"))

    def test_on_codex_the_rooms_harness_is_codex_s(self):
        import chain
        self.assertIn("harness/codex-t3.md", chain.expected(codex=True)["05"])
        self.assertNotIn("harness/claude-t3.md", chain.expected(codex=True)["04"])
        self.assertIn("harness/claude-t3.md", chain.expected()["05"])

    def test_a_directory_s_trailing_slash_is_the_same_path(self):
        import chain
        self.assertTrue(chain.same("ADRS: /a/docs/adr   X: 1", "ADRS: /a/docs/adr/   X: 1"))
        self.assertTrue(chain.same("ADRS: /a/docs/adr", "ADRS: /a/docs/adr/"))
        self.assertFalse(chain.same("ADRS: /a/docs/adrs", "ADRS: /a/docs/adr/"))


if __name__ == "__main__":
    unittest.main()
