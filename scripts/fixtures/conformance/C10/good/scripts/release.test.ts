// A test may start a busy shell to measure (release.test.ts).
export const busy = ["sh", ["-c", "while :; do :; done"]] as const;
