// The verdicts, the levels and the next steps of a report: their words, their colours and their sums.
import { Badge, ChartPalette } from "@cloudflare/kumo";

import type { Level, LevelFind, ReportRow, Sum, Verdict, Waits } from "../contract.ts";

/** Each verdict, in the order of the page. */
export const VERDICTS: readonly Verdict[] = ["right", "initial", "closed", "wrong"];

const WORDS: Readonly<Record<Verdict, readonly [word: string, look: "error" | "neutral" | "success" | "warning"]>> = {
  right: ["Checked", "error"],
  initial: ["Not reviewed", "neutral"],
  closed: ["Closed", "success"],
  wrong: ["Wrong", "warning"],
};

export const word = (verdict: Verdict): string => WORDS[verdict][0];

/** `name`: another word for it, because what one review says is no checked report. */
export function VerdictBadge({
  verdict,
  name,
}: {
  readonly verdict: Verdict;
  readonly name?: string | null | undefined;
}) {
  return (
    <Badge variant={WORDS[verdict][1]} appearance="dot">
      {name ?? word(verdict)}
    </Badge>
  );
}

/** Each step that a report can wait for, in their order: its name, and what it says. */
export const WAITS: Readonly<Record<Waits, readonly [word: string, text: string]>> = {
  first: ["Waits for first review", "An AI says if the report is right."],
  second: ["Waits for second review", "One review is done. Another model does the second one."],
  decision: ["Reviews disagree", "The two reviews do not say the same. A stronger model decides."],
};

export const STEPS: readonly Waits[] = ["first", "second", "decision"];

/** A report that is right, and whose code or rule changed after that. */
export const OUTDATED: readonly [word: string, text: string] = [
  "Maybe corrected",
  "The code or the rule changed after the last review, and no look read it yet.",
];

/** Where a report is: its verdict, and what it waits for. */
export function Status({
  row: { verdict, waits, outdated },
}: {
  readonly row: Pick<ReportRow, "outdated" | "verdict" | "waits">;
}) {
  return (
    <>
      {/* With a next step, "Not reviewed" says nothing more, and is not true after the first review. */}
      {(verdict !== "initial" || waits == null) && <VerdictBadge verdict={verdict} />}
      {outdated && (
        <span title={OUTDATED[1]}>
          <Badge variant="info">{OUTDATED[0]}</Badge>
        </span>
      )}
      {waits != null && (
        <span title={WAITS[waits][1]}>
          <Badge
            variant={waits === "decision" ? "info" : "neutral"}
            // The colour of this one fills it, because it waits for a stronger model.
            appearance={waits === "decision" ? "filled" : "dot"}
          >
            {WAITS[waits][0]}
          </Badge>
        </span>
      )}
    </>
  );
}

const LEVELS: Readonly<Record<Level, readonly [word: string, text: string]>> = {
  user: ["Wrong for a person", "A person gets a wrong result today, or a text that does not help them."],
  conflict: [
    "Conflict in the code",
    "Two places can give different results today, or a text says a thing that is not true.",
  ],
  later: ["Can go wrong later", "Nothing is wrong today. It goes wrong only when somebody changes the code."],
};

/** The level of a checked report: its name, and what it says. */
export const levelWords = (level: Level | null | undefined): readonly [word: string, text: string] =>
  level == null ? ["Importance not known", "The next review gives the level."] : LEVELS[level];

/** The levels as the filter has them, the most important one first. */
export const LEVEL_FINDS: readonly LevelFind[] = ["user", "conflict", "later", "unknown"];

export const levelOf = (find: LevelFind): Level | null | undefined => (find === "unknown" ? null : find);

/** The level of a checked report. The colour shows the important ones. */
export function LevelText({ level }: { readonly level: Level | null | undefined }) {
  const [name, text] = levelWords(level);
  const look = { user: "font-semibold text-kumo-danger", conflict: "font-semibold text-kumo-warning", later: "" };
  return (
    <span title={text} className={`text-[13px] ${(level != null && look[level]) || "text-kumo-subtle"}`}>
      {name}
    </span>
  );
}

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

export const packageKey = (sum: Pick<Sum, "package" | "repository">): string => sum.package;

/** Only for the sums of one repository: another one can have another rule with this name. */
export const sentenceKey = (sum: Sum): string => `${sum.rule} ${sum.sentence}`;
