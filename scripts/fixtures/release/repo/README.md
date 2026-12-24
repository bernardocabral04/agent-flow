# The Release's fixture repo

`scripts/release.test.ts` copies this folder into a temp git repo and runs the
whole Release over it. It stands in for the agent-flow repo's sources of the
plugin tree: the Role skills, the gates reference, the Harness files, the
Vendored skills, `NOTICE` and the workspace version in `Cargo.toml`. Every
file is a placeholder; none is the real text.
