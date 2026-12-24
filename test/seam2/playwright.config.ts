// Seam 2: Playwright against the built page and two test-instance daemons
// (`fixture.ts`), in both colour schemes (VW-5). `global-setup.ts` builds the
// binary and the page once. Run from the repo's root:
//
//   bun x playwright test -c test/seam2/playwright.config.ts --workers=2
//
// Traces and screenshots of a failure go to `--output` (default
// `test/seam2/test-results`).

import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  globalSetup: "./global-setup.ts",
  timeout: 60_000,
  expect: { timeout: 15_000 },
  forbidOnly: process.env.CI !== undefined,
  reporter: [["list"]],
  use: {
    browserName: "chromium",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    { name: "dark", use: { colorScheme: "dark" } },
    { name: "light", use: { colorScheme: "light" } },
  ],
});
