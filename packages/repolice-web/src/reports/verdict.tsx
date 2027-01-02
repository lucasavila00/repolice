// The verdicts and the levels of a report: their words, their colours and their sums.
import { Badge, ChartPalette } from "@cloudflare/kumo";

import type { Level, Sum, Verdict } from "../contract.ts";

/** Each verdict, in the order of the page. */
export const VERDICTS: readonly Verdict[] = ["right", "initial", "closed", "wrong"];

const WORDS: Readonly<Record<Verdict, readonly [word: string, look: "error" | "neutral" | "success" | "warning"]>> = {
  right: ["Checked", "error"],
  initial: ["Not reviewed", "neutral"],
  closed: ["Closed", "success"],
  wrong: ["Wrong", "warning"],
};

export const word = (verdict: Verdict): string => WORDS[verdict][0];

export function VerdictBadge({ verdict }: { readonly verdict: Verdict }) {
  return (
    <Badge variant={WORDS[verdict][1]} appearance="dot">
      {word(verdict)}
    </Badge>
  );
}

const LEVELS: Readonly<Record<Level, readonly [word: string, text: string]>> = {
  user: ["User", "A person gets a wrong result today, or a text that does not help them."],
  conflict: ["Conflict", "Two places can give different results today, or a text says a thing that is not true."],
  later: ["Later", "Nothing is wrong today. It goes wrong only when somebody changes the code."],
};

/** The level of a checked report: its name, and what it says. */
export const levelWords = (level: Level | null | undefined): readonly [word: string, text: string] =>
  level == null ? ["Not known yet", "The next review gives the level."] : LEVELS[level];

const COLORS: Readonly<Record<Verdict, (isDark: boolean) => string>> = {
  right: (isDark) => ChartPalette.categorical(0, isDark),
  initial: (isDark) => ChartPalette.semantic("Disabled", isDark),
  closed: (isDark) => ChartPalette.categorical(4, isDark),
  wrong: (isDark) => ChartPalette.categorical(5, isDark),
};

/** The colour of a verdict in a chart. What has no review is grey: it has no result. */
export const color = (verdict: Verdict, isDark: boolean): string => COLORS[verdict](isDark);

export type Counts = Readonly<Record<Verdict, number>>;

export function counts(sums: readonly Sum[]): Counts {
  const all = { right: 0, initial: 0, closed: 0, wrong: 0 };
  for (const { verdict, count } of sums) all[verdict] += count;
  return all;
}

export const total = (of: Counts): number => VERDICTS.reduce((sum, verdict) => sum + of[verdict], 0);

/** The open reports: a checked one, and one with no review. */
export const open = (of: Counts): number => of.right + of.initial;

/** How many of the reviewed reports were right, in percent. A closed one was right before. Null: no review yet. */
export function rightPercent(of: Counts): number | null | undefined {
  const reviewed = of.right + of.closed + of.wrong;
  return reviewed === 0 ? null : Math.round(((of.right + of.closed) * 100) / reviewed);
}

/** The sums in groups by `key`, in the order that they come. */
export function groups(sums: readonly Sum[], key: (sum: Sum) => string): readonly (readonly Sum[])[] {
  return [...Map.groupBy(sums, key).values()];
}

export const packageKey = (sum: Sum): string => sum.package;

/** Only for the sums of one repository: another one can have another rule with this name. */
export const sentenceKey = (sum: Sum): string => `${sum.rule} ${sum.sentence}`;
