# The Garden retro, before the hand-back

Read this after the last stage's Integration has merged and its FULL sweep passed on the actual head (ADR 0015, flow 8). It turns a mistake the build made twice into a check. An Orch does no retro: its READY hands its `## Classes` lines to main, which copies them into its own INDEX first.

## Count the classes

Read `## Classes`. **Seen twice** means one CLASS on lines for two or more different tickets; repeats within one ticket do not count.

- **A CLASS seen twice on tickets in scope** joins ONE **Garden ticket**, which covers every such CLASS.
- **Every other CLASS** (seen once, seen outside scope, or with no contract at all) becomes a carry-forward: `CLASS <class> seen <n>× (<tickets>)`.

## The Garden ticket

It is a contract ticket. Per CLASS it holds:

- **With a conformance command**: a new check `C<n>` registered in the conformance command, its first ledger holding every current offender, measured, and the CLASS's recipe row's Check cell set to `C<n>`. A slug CLASS first gets a new recipe row with a new rule ID (one past the highest ever used in its area).
- **With CONFORMANCE `none`**: a recipe row with Check `review`. A rule-ID CLASS whose row is already `review` becomes a carry-forward instead.

Its `**Owns:**` lines name the recipe, the conformance command's files and the new ledgers.

## Run it

1. Write the ticket and record it: `ticket <path>` with its size and the next stage number.
2. Dispatch a lane off the integration head, as `build` §3 says.
3. Judge it with the normal verdict, under the contract-ticket exemption (it creates a new check's first ledger).
4. Merge it, run the FULL sweep again on the actual head, then LEDGER-COUNT for the LEDGER line's `now`.

A Garden ticket is not a scope expansion beyond the map: it stops for nobody.

## The hand-back gains

- the Garden ticket in the ticket table;
- the LEDGER line, `LEDGER: <start> → <now>`;
- one line per new check: `- new check C<n> for <rule ID>: first ledger <k>`.
