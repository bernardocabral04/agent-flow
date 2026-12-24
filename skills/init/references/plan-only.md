# `--plan-only`

Read when Bernardo's arguments carry `--plan-only`, or when the notebook's header holds `PLAN-ONLY: yes`. He wants to review the stage map before any lane runs.

1. Write `PLAN-ONLY: yes` in the notebook header, beside `EFFORT:`. On a resume the line is already there.
2. Run steps 1 to 5 as usual: the rooms, the spec and the tickets all still happen.
3. At step 6, invoke `agent-flow:build`. It sees `PLAN-ONLY: yes` and stops once it has written its stage map to the notebook, before any worktree exists or any lane launches.
4. Present the plan in one message:
   - the stages, with each stage's tickets;
   - each ticket's owned files;
   - the tickets that would be dispatched first;
   - the number of Groups, and any Orch the plan makes.
5. Open an `fyi` ask titled "The plan is ready" whose body is that message, then end your turn. Nothing more runs.

**He re-runs `agent-flow:init` without `--plan-only`** while the notebook holds `PLAN-ONLY: yes`. Resume as `references/resume.md` says, and at its last step do the following in order instead of going on:
1. Drop the `PLAN-ONLY:` line.
2. Close the `fyi` ask.
3. Invoke `agent-flow:build` to launch the build from its stage map.

**He answers the ask with changes instead.** Apply them to the tickets, record each changed `ticket` again, and invoke `agent-flow:build` to rewrite its stage map. Then present the plan again.
