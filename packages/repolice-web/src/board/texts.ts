// Times and numbers, as a person reads them.

/** 12,345 */
export const thousands = (count: number): string => count.toLocaleString("en-US");

/** 2 units at most: `4.2 s`, `3 min 5 s`, `2 h 10 min`, `3 d 4 h`. */
export function long(seconds: number): string {
  if (seconds < 9.95) return `${Math.max(0, seconds).toFixed(1)} s`;
  const all = Math.round(seconds);
  if (all < 60) return `${String(all)} s`;
  const [big, small, unit, part] =
    all < 3600
      ? [all / 60, all % 60, "min", "s"]
      : all < 86_400
        ? [all / 3600, (all % 3600) / 60, "h", "min"]
        : [all / 86_400, (all % 86_400) / 3600, "d", "h"];
  const rest = Math.floor(small);
  return `${String(Math.floor(big))} ${unit}${rest === 0 ? "" : ` ${String(rest)} ${part}`}`;
}

/** A time that is not exact: with one unit when it is less than an hour. */
export const about = (seconds: number): string =>
  seconds < 3600 ? long(Math.max(1, Math.round(seconds / 60)) * 60) : long(seconds);

/** A time of the server as a number, in milliseconds. */
export const instant = (time: string): number => new Date(time).getTime();

/** How many seconds are between two times of the server. */
export const between = (from: string, to: string): number => (instant(to) - instant(from)) / 1000;

/** How long ago, with one unit. */
export function ago(time: string, now: string): string {
  const seconds = between(time, now);
  if (seconds < 60) return "now";
  if (seconds < 3600) return `${String(Math.floor(seconds / 60))} min ago`;
  if (seconds < 86_400) return `${String(Math.floor(seconds / 3600))} h ago`;
  return `${String(Math.floor(seconds / 86_400))} d ago`;
}

/** Jobs in an hour. */
export function perHour(perSecond: number): string {
  const rate = perSecond * 3600;
  return rate < 10 ? rate.toFixed(1) : thousands(Math.round(rate));
}

const MOMENT = new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "medium" });

/** `14:05`, in the time zone of the person. */
export const clock = (time: number): string => new Intl.DateTimeFormat("en-GB", { timeStyle: "short" }).format(time);

/** `1 Jan 2027, 14:05:09`, in the time zone of the person. */
export const moment = (time: string): string => MOMENT.format(instant(time));
