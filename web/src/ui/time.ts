// Ages and times as the chips print them. An age is whole minutes, hours and
// minutes, or days and hours, in the words of `words.ts` (`6m`, `3h 20m`,
// `2d 4h`); a time is the clock (`14:02`) today and the day before it
// otherwise (`11 Dec 14:02`), on this device's clock and locale's time zone.

import { AGE_DAYS, AGE_HOURS, AGE_MINUTES, SPACE } from "../generated/words";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** `ms` as an age: `6m`, `3h 20m`, `2d 4h`; a negative span reads `0m`. */
export function ageText(ms: number): string {
  const span = Math.max(0, ms);
  if (span < HOUR) return `${Math.floor(span / MINUTE)}${AGE_MINUTES}`;
  if (span < DAY) {
    const minutes = Math.floor((span % HOUR) / MINUTE);
    return `${Math.floor(span / HOUR)}${AGE_HOURS}${SPACE}${minutes}${AGE_MINUTES}`;
  }
  const hours = Math.floor((span % DAY) / HOUR);
  return `${Math.floor(span / DAY)}${AGE_DAYS}${SPACE}${hours}${AGE_HOURS}`;
}

const CLOCK = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" });
const DAY_AND_CLOCK = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
});

/** `at` as a time: `14:02` today, `11 Dec 14:02` before. */
export function timeText(at: number, now: number = Date.now()): string {
  const sameDay = new Date(at).toDateString() === new Date(now).toDateString();
  return (sameDay ? CLOCK : DAY_AND_CLOCK).format(at).replace(",", "");
}
