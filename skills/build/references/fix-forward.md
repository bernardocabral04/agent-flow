# Fix-forward: a defect in merged work

Read this when a finding traces to work already merged: an Integration sweep, a later ticket's merge gate, or a verdict that finds the cause outside the READY lane's diff. A merge-gate conflict is not one: `build` §7 steers that lane.

Merged work is never reverted and never edited by hand. The fix is a ticket like any other.

1. **Write the ticket**: the next free ticket number, `**Size:**`, its `**Follows:**` line when its files are in scope, and `**Owns:**` lines for exactly the files it fixes and their tests. What it fixes, and the finding with its evidence, go in its body.
2. **Record it**: `ticket <path>` with its size and stage. One Decisions line: `<new ticket> fixes <merged ticket>'s defect: <the finding in one line>`.
3. **Edges**: when the finding blocks a ticket still open (the Integration whose sweep went red, say), add the new ticket to that ticket's `**Blocked by:**` line and record it again with the same size and stage.
4. **Dispatch and judge it** as any ticket, from the drill's `DISPATCHABLE` row.

A fix-forward ticket is not a scope expansion beyond the map, and it asks Bernardo nothing.
