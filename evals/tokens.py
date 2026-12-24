#!/usr/bin/env python3
"""Measured runner input tokens per eval run, by role and arm (ported from
matt-board's tokens.py). Each run's input = the role's skill(s), its Harness
file and references, the brief, the docs fixture and the scenario fixture,
plus a fixed overhead. Codex runs record no usage and are left out."""

import collections
import json

import harness

agg = collections.defaultdict(lambda: [0, 0])
roles = {}
for sc in harness.load_scenarios():
    roles[sc["id"]] = sc["role"]
for arm in ("baseline", "new"):
    for f in harness.ARM_DIRS[arm].glob("*.grade.json"):
        role = roles.get(f.name.rsplit("-", 1)[0])
        u = json.loads(f.read_text()).get("runner_usage", {})
        tok = sum(u.get(k, 0) for k in ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"))
        if role and tok:
            agg[(role, arm)][0] += tok
            agg[(role, arm)][1] += 1
print("| Role | baseline tokens/run | new tokens/run | change |\n|---|---|---|---|")
for role in sorted({r for r, _ in agg}):
    (bt, bn), (nt, nn) = agg[(role, "baseline")], agg[(role, "new")]
    b = bt / bn if bn else 0
    n = nt / nn if nn else 0
    change = f"{(n - b) / b * 100:+.0f}%" if b and n else "—"
    print(f"| {role} | {b:,.0f} | {n:,.0f} | {change} |")
