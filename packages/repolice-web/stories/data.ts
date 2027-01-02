// The example data. The reports are those of a real run on aula, in reports.json.
import type {
  Because,
  Board,
  Call,
  Calls,
  CheckOf,
  Finding,
  Level,
  List,
  PackageLook,
  Review,
  Step,
  Sum,
  Verdict,
  Waits,
} from "../src/contract.ts";
import { VERDICTS } from "../src/reports/verdict.tsx";
import found from "./reports.json";

const NOW = Date.parse("2027-01-01T15:00:00Z");
const ago = (minutes: number): string => new Date(NOW - minutes * 60_000).toISOString();

const LEVELS: readonly Level[] = ["user", "conflict", "later"];
const STEPS: readonly (Waits | null | undefined)[] = ["first", "second", null];

export const REPORTS: readonly Finding[] = found.map((report) => ({
  ...report,
  archived: false,
  verdict: VERDICTS.find((verdict) => verdict === report.verdict) ?? "initial",
  // Some have no level yet.
  level: report.verdict === "right" ? LEVELS[report.id % 4] : null,
  waits: report.verdict === "initial" ? STEPS[report.id % 3] : null,
  reviews: [],
  outdated: report.verdict === "right" && report.id % 5 === 0,
}));

/** Two reviews that do not agree. */
const REVIEWS: readonly Review[] = [
  {
    verdict: "right",
    level: "conflict",
    why: "`redraw` builds its own chapter, and the README says that there is only one. So the two tables of `main.rs` do not compare.",
    model: "deepseek-v4.1-flash-1214",
  },
  {
    verdict: "wrong",
    level: null,
    why: "The README refuses a second chapter for the same measure. `redraw` measures another thing, and its table says so.",
    model: "glm-5.3-flash",
  },
];

/** The reports with this verdict wait for a decision. */
export const disagreed = (verdict: Verdict): readonly Finding[] =>
  REPORTS.filter((report) => report.verdict === verdict).map((report) => ({
    ...report,
    waits: "decision",
    reviews: REVIEWS,
  }));

/** As many reports as the real repository had: most of them have no level and no review yet. */
export const MANY: readonly Finding[] = (
  [
    [1, "right", "user", null],
    [9, "right", "conflict", null],
    [93, "right", "later", null],
    [262, "right", null, null],
    [214, "initial", null, "first"],
    [131, "initial", null, "second"],
    [9, "initial", null, "decision"],
    [22, "closed", null, null],
    [141, "wrong", null, null],
  ] as const
).flatMap(([count, verdict, level, waits], kind) =>
  Array.from({ length: count }, (_, index) => REPORTS[(index * 7 + kind) % REPORTS.length]).flatMap((report, index) =>
    report == null
      ? []
      : [
          {
            ...report,
            id: 1000 * (kind + 1) + index,
            verdict,
            level,
            waits,
            outdated:
              verdict === "right" &&
              (report.package.length % 4 === 0 ||
                (report.package === "crates/aula-runtime" && report.rule === "the-author-decides")),
            why: verdict === "initial" ? null : report.why,
            reviews: waits === "decision" ? REVIEWS : [],
          },
        ],
  ),
);

/** Another repository. It has rules with the same names, and they are not the same rules. */
export const SHOP: readonly Finding[] = REPORTS.slice(0, 14).map((report, index) => ({
  ...report,
  id: 900 + index,
  repository: "acme/shop",
  package: `packages/${["cart", "prices", "orders"][index % 3] ?? ""}`,
}));

/** Each rule with each package. `waits` is the part that waits for a look, and some of them run. */
export const checks = (waits: number, reports: readonly Finding[]): readonly CheckOf[] => {
  const packages = [...new Set(reports.map((report) => report.package))].toSorted();
  const rules = ["a-rule-has-no-special-case", "one-place-for-each-thing", "the-author-decides", "the-role-decides"];
  return rules
    .flatMap((rule) => packages.map((name) => ({ package: name, rule })))
    .map((pair, index) => {
      const step = (isLeft: boolean): Step => (!isLeft ? "done" : index % 17 === 0 ? "runs" : "waits");
      const has = (of: Waits): boolean =>
        reports.some((report) => report.package === pair.package && report.rule === pair.rule && report.waits === of);
      return {
        ...pair,
        look: step((index * 37) % 100 < waits * 100),
        first: step(has("first")),
        second: step(has("second")),
        decision: step(has("decision")),
      };
    });
};

const BECAUSE: readonly (Because | null | undefined)[] = ["code", null, "rule", "code"];

/** One look for each rule: the last one of them had none. */
export const looks = (name: string): readonly PackageLook[] =>
  checks(0, MANY)
    .filter((check) => check.package === name)
    .map((check, index) => ({
      check: { ...check, look: BECAUSE[index] == null ? "done" : index === 3 ? "runs" : "waits" },
      because: BECAUSE[index],
      changedAt: ago(50),
      last: {
        at: ago(200 + index * 60),
        commit: "27a99a5145486431470ccd728c8cc4ca804d43be",
        model: "deepseek-v4.1-flash-1214",
        opinion:
          "The package is near the goal. The weakest thing is that `size` has two types for the same thing: one in bytes, and one that a page reads.",
      },
    }));

export const REPOSITORIES: readonly string[] = ["acme/shop", "lucasavila00/aula"];

export const unreviewed = (reports: readonly Finding[]): readonly Finding[] =>
  reports.map((report) => ({
    ...report,
    verdict: "initial",
    level: null,
    outdated: false,
    waits: "first",
    why: null,
    reviewedAt: null,
  }));

/** As the server does it: one sum for each package, sentence, verdict, level and next step. */
export function sums(reports: readonly Finding[]): readonly Sum[] {
  const first = (sentence: string): string => (sentence.split(". ")[0] ?? "").replace(/\.$/, "");
  const key = (report: Finding): string =>
    [
      report.repository,
      report.package,
      report.rule,
      first(report.sentence),
      report.verdict,
      report.level,
      report.waits,
      report.archived,
      report.outdated,
    ].join("|");
  return [...Map.groupBy(reports, key).values()].flatMap((group) =>
    group
      .slice(0, 1)
      .map(({ repository, package: name, rule, sentence, verdict, level, waits, archived, outdated }) => ({
        repository,
        package: name,
        rule,
        sentence: first(sentence),
        verdict,
        level,
        waits,
        archived,
        outdated,
        count: group.length,
      })),
  );
}

/** In the order of the server: by the levels of the package, and then by the level of the report. */
export function list(reports: readonly Finding[], shown: readonly Verdict[]): List {
  const some = reports.filter(({ verdict }) => shown.includes(verdict));
  const place = ({ verdict, level }: Finding): number =>
    verdict !== "right" ? 4 : level == null ? 3 : LEVELS.indexOf(level);
  const weight = (group: readonly Finding[]): number =>
    [0, 1, 2, 3].reduce((sum, at) => sum * 100 + group.filter((report) => place(report) === at).length, 0);
  const rows = [...Map.groupBy(some, (report) => `${report.repository} ${report.package}`).values()]
    .toSorted((a, b) => weight(b) - weight(a))
    .flatMap((group) => group.toSorted((a, b) => place(a) - place(b)));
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

const DEEPSEEK = "deepseek-v4.1-flash-1214";
const QUEUE = "Queue: suspect 84 wait, 3 run; review 9 wait, 0 run; decide 0 wait, 0 run";
const CALL = {
  repository: "lucasavila00/aula",
  model: DEEPSEEK,
  person: "ana@example.com",
  job: null,
  hasJob: false,
} as const;
const TAKE = { repository: "lucasavila00/aula", model: DEEPSEEK } as const;

/** One call of each kind, the newest first. */
const KINDS: readonly Omit<Call, "id" | "calledAt">[] = [
  {
    ...CALL,
    tool: "take",
    ending: "invalid",
    model: null,
    input: { repository: "lucasavila00/aula", kind: "suspect" },
    said: "The input is wrong: missing field `model`.",
  },
  {
    ...CALL,
    tool: "done",
    ending: "ok",
    job: 412,
    hasJob: true,
    input: { ticket: "not saved", answer: "in the job" },
    said: `Saved. DONE task 412: suspect the-role-decides crates/aula-cloud-bff, 2 places. ${QUEUE}.`,
  },
  {
    ...CALL,
    tool: "take",
    ending: "ok",
    job: 412,
    hasJob: true,
    input: TAKE,
    said: "Task 412: suspect the-role-decides crates/aula-cloud-bff.",
  },
  {
    ...CALL,
    tool: "take",
    ending: "refused",
    model: "opencode",
    input: { ...TAKE, model: "opencode" },
    said: "REFUSED: the model opencode is not registered on this server. You did no task, and this does not say that the queue is empty. Do no task, tell the person, and do not try another name. Your last message is this text.",
  },
  {
    ...CALL,
    tool: "take",
    ending: "empty",
    model: "glm-5.4",
    input: { ...TAKE, model: "glm-5.4", kind: "decide" },
    said: `NO decide TASK. There is no work for glm-5.4 now. ${QUEUE}.`,
  },
  {
    ...CALL,
    tool: "done",
    ending: "refused",
    job: 409,
    hasJob: true,
    input: { ticket: "not saved", answer: { outcomes: [{ right: "`render` calls it with an empty list." }] } },
    said: "The task has 2 reports, and you sent 1 outcomes.",
  },
  {
    ...CALL,
    tool: "release",
    ending: "ok",
    job: 398,
    input: { repository: "lucasavila00/aula", number: 398 },
    said: "Task 398 is free for another AI. Its old ticket does not work now.",
  },
  {
    ...CALL,
    tool: "upload",
    ending: "ok",
    model: null,
    person: null,
    input: { repository: "lucasavila00/aula", commit: "883d7ebc13ee178253092b0c35be8b032ff4027b", checks: 153 },
    said: "lucasavila00/aula: 12 of 153 checks need a new look.",
  },
  {
    ...CALL,
    tool: "push",
    ending: "ok",
    model: null,
    input: { repository: "lucasavila00/aula" },
    said: "It gave the command, whose URL works for five minutes.",
  },
  {
    ...CALL,
    tool: "fail",
    ending: "error",
    repository: null,
    model: null,
    input: { ticket: "not saved", why: "The checkout has no access to the repository." },
    said: "repolice failed: its log has the error",
  },
];

/** The calls of `count` minutes. */
export function calls(count: number): Calls {
  const all = Array.from({ length: count }, (_, index) => ({ index, kind: KINDS[index % KINDS.length] })).flatMap(
    ({ index, kind }) => (kind == null ? [] : [{ ...kind, id: 9000 - index, calledAt: ago(index * 7) }]),
  );
  const ended = KINDS.map(({ repository, model, tool, ending }, kind) => ({
    repository,
    model,
    tool,
    ending,
    count: all.filter((_, index) => index % KINDS.length === kind).length,
  })).filter((sum) => sum.count > 0);
  return { now: ago(0), sums: ended, rows: all.slice(0, 50), page: 1, pageSize: 50 };
}
