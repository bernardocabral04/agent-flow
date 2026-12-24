# Fixture upstream

The upstream repo `scripts/vendor-update.test.ts` builds in a temp dir and
fetches by commit: a stand-in for github.com/mattpocock/skills, laid out as it
is (`skills/<area>/<skill>/`). Not a skill itself; never vendored.
