// The example data. The reports are those of a real run on aula, in reports.json.
import type { Board, Finding, List, Sum, Verdict } from "../src/contract.ts";
import { VERDICTS } from "../src/reports/verdict.tsx";
import found from "./reports.json";

const NOW = Date.parse("2027-01-01T15:00:00Z");
const ago = (minutes: number): string => new Date(NOW - minutes * 60_000).toISOString();

export const REPORTS: readonly Finding[] = found.map((report) => ({
  ...report,
  verdict: VERDICTS.find((verdict) => verdict === report.verdict) ?? "initial",
}));

/** Another repository. It has rules with the same names, and they are not the same rules. */
export const SHOP: readonly Finding[] = REPORTS.slice(0, 14).map((report, index) => ({
  ...report,
  id: 900 + index,
  repository: "acme/shop",
  package: `packages/${["cart", "prices", "orders"][index % 3] ?? ""}`,
}));

export const REPOSITORIES: readonly string[] = ["acme/shop", "lucasavila00/aula"];

export const unreviewed = (reports: readonly Finding[]): readonly Finding[] =>
  reports.map((report) => ({ ...report, verdict: "initial", why: null, reviewedAt: null }));

/** As the server does it: one sum for each package, sentence and verdict. */
export function sums(reports: readonly Finding[]): readonly Sum[] {
  const first = (sentence: string): string => (sentence.split(". ")[0] ?? "").replace(/\.$/, "");
  const key = (report: Finding): string =>
    [report.repository, report.package, report.rule, first(report.sentence), report.verdict].join("|");
  return [...Map.groupBy(reports, key).values()].flatMap((group) =>
    group.slice(0, 1).map(({ repository, package: name, rule, sentence, verdict }) => ({
      repository,
      package: name,
      rule,
      sentence: first(sentence),
      verdict,
      count: group.length,
    })),
  );
}

export function list(reports: readonly Finding[], shown: readonly Verdict[]): List {
  const rows = reports.filter(({ verdict }) => shown.includes(verdict));
  return { sums: sums(reports), rows: rows.slice(0, 50), page: 1, pageSize: 50 };
}

export const BOARD: Board = {
  now: ago(0),
  queues: [{ name: "lucasavila00/aula", isPaused: false }],
  jobNames: ["decide", "review", "suspect"],
  counts: [
    { state: "active", count: 3 },
    { state: "waiting", count: 9 },
    { state: "completed", count: 15 },
  ],
  speed: { perSecond: 0.028, medianSeconds: 71, slowSeconds: 190, oldestWaitingSeconds: 1240 },
  ended: Array.from({ length: 24 }, (_, index) => ({
    from: ago((24 - index) * 5),
    completed: index > 19 ? index - 16 : 0,
    failed: index === 21 ? 1 : 0,
  })),
  page: 1,
  pageSize: 50,
  jobs: Array.from({ length: 12 }, (_, index) => ({
    id: 20 + index,
    queue: "lucasavila00/aula",
    name: index < 3 ? "suspect" : "review",
    state: index < 3 ? "active" : "waiting",
    data: `commit: 883d7ebc13…, ${index < 3 ? "model: deepseek-v4.1-flash-1214, " : ""}package: crates/aula-${String(index)}, package_hash: ea3f39ef11…, rule: the-role-decides`,
    error: null,
    worker: index < 3 ? "ana@example.com" : null,
    attempts: index < 3 ? 1 : 0,
    addedAt: ago(20),
    takenAt: index < 3 ? ago(1 + index) : null,
    finishedAt: null,
  })),
};
