# Seam 2's common fixtures

The state each test-instance daemon starts from, copied whole into its state
directory (`<home>/.local/state/agent-flow/`) by `test/seam2/fixture.ts`:

- `box/`: the box, Environment `env-seam2-box`, with the effort
  `alpha-2026-12-12` (main's Status Record and room 04's Record).
- `mac/`: the Mac, Environment `env-seam2-mac`, with the effort
  `beta-2026-12-12`.

Each journal line is a Record write as `crates/store/src/journal_write.rs`
appends it: `{ v, at, effort, writer, op }`, with `at` on 2025-12-12. A spec
that needs another state adds its own folder beside its spec, never here.
