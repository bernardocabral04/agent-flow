# Resume, and a change of main

Read when this effort's notebook, `<SCRATCH>/INDEX.md`, already holds an `EFFORT:` line. An effort passes through several main sessions, one at a time, all in its own Environment. Resuming never charts again: the notebook, the Records, the briefs, the worktrees and the branches hold everything.

## 1. Who you are

Run `agent-flow whoami`.
- **It names you main of this effort.** You are the same main, invoked again. Go to step 3.
- **It refuses (no Record names this thread), or names another role.** You are a new main. Go to step 2.

## 2. Take the effort over

1. Read the old main's thread id from `agent-flow show <effort>`, before any write.
2. Write the `main-thread` op with your own thread id. It is your first write, and the takeover's one Record write made before the notebook.
3. **A refusal saying the effort lives in another Environment** ends here. Tell Bernardo the effort's Environment, and that its main must run there. To move it, he finishes or abandons it and starts another effort here. Change nothing else.
4. **Your children.** A new main cannot adopt the old main's children. Take the effort's live Sub-sessions from the notebook rows and `agent-flow show <effort>`: every room not resolved or dropped, every Orch whose Group is not all merged, and every lane not merged or cancelled (an Orch's own lanes and Reviewers are the Orch's: its re-launch takes them over). The STOP message is, exactly, `STOP · <your thread id> took over this effort · end your turn and do nothing more`. Re-launch each one:
   1. Mark its notebook row replaced, then write `detach` for it. `whoami` then stops naming its old thread.
   2. Send its old thread the STOP message, then archive it, before its replacement starts: a lane's goes on in the same worktree.
   3. Re-launch it as your own child, from its own brief file, under the same name. A room re-runs `room create`, which keeps its Cards. A lane works on in its own worktree, where its commits and edits survive. An Orch takes over its own lanes and Reviewers as `orch`'s "Re-launched" says.
   4. Write its new notebook row and `attach` it with the new thread id.

   **Reviewers** are not re-launched. For each live one of yours: `detach` it, send it the STOP message, archive it, and clear its notebook `reviewer` cell. `build` §6 gives its ticket a new Reviewer at its next verdict that needs one.
5. **The old main's thread.** Send it the STOP message too, and never archive it: Bernardo may still read it.

## 3. Reconcile

1. **Asks.** First, an ask that `agent-flow show <effort>` shows open with no `ASK:` line gets its line now. Then, for each `ASK:` line in the notebook, run `agent-flow ask pending`:
   - an answer is waiting: act on it and close the ask;
   - no answer: the ask stays open;
   - the log has no such ask: drop the line.
2. **Sub-sessions.** Compare the notebook's rows with `agent-flow show <effort>` and `git worktree list`. A Sub-session whose thread lives resumes by its thread id, on its next message from you. Re-launch one from its brief only when reading its thread finds it gone or archived: `detach`, launch, `attach`.
3. **Rooms with pending Sends.** A room the snapshot shows with an unapplied Send gets `PENDING NN`.
4. **The last write.** If the notebook records a state change whose Record write is missing, issue that write again. A refusal saying it already landed counts as success.

## 4. Go on

Read `NEXT:` and continue at the step it names.
- **The notebook holds `PLAN-ONLY: yes`:** follow `references/plan-only.md`.
- **Charting, rooms, the spec or the tickets:** continue in `init`.
- **The build had begun** (the notebook holds a stage map): invoke `agent-flow:build`. Its own resume reconciles merges, verdicts and Reviewers.
- **The PR is open:** the effort waits only on the merge. Keep the `pr` ask open.
