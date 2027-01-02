// Written by ./contract.sh from crates/repolice-server/src/pages.rs. Do not edit.
import parse from "../generated/parser.js";

export type ActivityProps = { email: string, repositories: ReadonlyArray<string>, calls: Calls, find: CallFind, };

/**
 * What a client asks of the person. `local`: the client is on the computer of the person.
 */
export type AuthorizeProps = { client: string, redirectHost: string, local: boolean, handle: string, };

/**
 * Why a check waits for a look.
 */
export type Because = "new" | "rule" | "code" | "full";

/**
 * The list.
 */
export type Board = { 
/**
 * The time of the numbers.
 */
now: string, 
/**
 * The queues of the filter.
 */
queues: ReadonlyArray<Queue>, 
/**
 * The names of the jobs of the queue, for the filter.
 */
jobNames: ReadonlyArray<string>, 
/**
 * The number of jobs in each state.
 */
counts: ReadonlyArray<Count>, 
/**
 * How fast the jobs end.
 */
speed: Speed, 
/**
 * The jobs that ended in each five minutes of the last two hours, the oldest first.
 */
ended: ReadonlyArray<Ended>, 
/**
 * The part of the list. A part after the end is the last one.
 */
page: number, 
/**
 * The most jobs of a part.
 */
pageSize: number, 
/**
 * The jobs of the part.
 */
jobs: ReadonlyArray<Row>, };

/**
 * A call. What is not known is null.
 */
export type Call = { id: number, calledAt: string, tool: string, ending: Ending, repository: string | null | undefined, model: string | null | undefined, person: string | null | undefined, job: number | null | undefined, 
/**
 * If the job is still there.
 */
hasJob: boolean, input: unknown, said: string, };

/**
 * The query string of the page. An absent or empty one is no filter.
 */
export type CallFind = { repository?: string | null | undefined, tool?: string | null | undefined, model?: string | null | undefined, show?: Show | null | undefined, 
/**
 * The part of the list: the first one is 1.
 */
page?: number | null | undefined, };

/**
 * How many calls of one repository, model, tool and ending there are.
 */
export type CallSum = { repository: string | null | undefined, model: string | null | undefined, tool: string, ending: Ending, count: number, };

/**
 * One part of the list, the newest call first, and the sums of all the calls.
 */
export type Calls = { now: string, sums: ReadonlyArray<CallSum>, rows: ReadonlyArray<Call>, page: number, pageSize: number, };

/**
 * A rule and a package, and where it is in each stage. It can be in more than one: a package changes while its reports wait for a review.
 */
export type CheckOf = { rule: string, package: string, look: Step, first: Step, second: Step, decision: Step, };

export type ConnectProps = { email: string, repositories: ReadonlyArray<string>, mcp: string, of: Of, };

/**
 * The jobs in a state.
 */
export type Count = { 
/**
 * The state.
 */
state: State, 
/**
 * How many.
 */
count: number, };

/**
 * The jobs that ended in five minutes.
 */
export type Ended = { 
/**
 * The start of the five minutes.
 */
from: string, 
/**
 * Those with a result.
 */
completed: number, 
/**
 * Those with no result.
 */
failed: number, };

/**
 * How a call ended.
 */
export type Ending = "ok" | "empty" | "refused" | "invalid" | "error";

export type ErrorProps = { status: number, message: string, };

/**
 * The query string of the list. An absent or empty one is no filter.
 */
export type Find = { repository?: string | null | undefined, package?: string | null | undefined, rule?: string | null | undefined, 
/**
 * The first sentence of `Sum`.
 */
sentence?: string | null | undefined, 
/**
 * With none: the open reports, which are right or have no review. With none and `waits`: each verdict, because a wrong or a
 * closed report can have a review again.
 */
verdict?: Verdict | null | undefined, 
/**
 * Only the checked reports of this level.
 */
level?: LevelFind | null | undefined, waits?: Waits | null | undefined, 
/**
 * With true: only the reports that can be corrected already. With false: only the others.
 */
outdated?: boolean | null | undefined, 
/**
 * Only the archived reports, with each verdict: repolice does not look at their package with their rule now. With none or false,
 * only the others.
 */
archived?: boolean | null | undefined, text?: string | null | undefined, 
/**
 * The part of the list: the first one is 1.
 */
page?: number | null | undefined, };

/**
 * A report with all that repolice knows.
 */
export type Finding = { 
/**
 * If repolice does not look at its package with its rule now.
 */
archived: boolean, 
/**
 * The sentence of the rule.
 */
sentence: string, 
/**
 * What the last review says.
 */
why: string | null | undefined, 
/**
 * The two reviews that do not agree, when it waits for a decision. If not, it is empty.
 */
reviews: ReadonlyArray<Review>, foundAt: string, reviewedAt: string | null | undefined, id: number, repository: string, package: string, rule: string, file: string, code: string, fact: string, verdict: Verdict, 
/**
 * Only of a checked report. With none, it is not known yet: the next review gives it.
 */
level: Level | null | undefined, 
/**
 * With none, it is in no open task.
 */
waits: Waits | null | undefined, 
/**
 * If it can be corrected already: it is right, the code or the rule changed after its last review, and no look read it yet.
 */
outdated: boolean, };

export type HomeProps = { email: string, list: ReadonlyArray<Repository>, sums: ReadonlyArray<Sum>, };

/**
 * One job. It never has the token of the lock: who has the token can end the job.
 */
export type Job = { 
/**
 * What the list has of it too.
 */
row: Row, 
/**
 * Its key.
 */
key: string, 
/**
 * The jobs that `pause` stops together.
 */
group: string, 
/**
 * A higher one comes first.
 */
priority: number, 
/**
 * The end of the lock of an active job.
 */
lockedUntil: string | null | undefined, 
/**
 * What the worker needs.
 */
data: unknown, 
/**
 * If it has a result. The result can be `null`.
 */
hasResult: boolean, 
/**
 * The result of a complete job.
 */
result: unknown, 
/**
 * The time of the answer.
 */
now: string, };

/**
 * The number of a job or of a report.
 */
export type JobPath = { id: number, };

export type JobProps = { email: string, repositories: ReadonlyArray<string>, job: Job, };

/**
 * The last `suspect` look of a check.
 */
export type LastLook = { at: string, 
/**
 * The commit that it read.
 */
commit: string, model: string | null | undefined, 
/**
 * How near the package is to the goal of the rule, and the weakest thing in it.
 */
opinion: string, };

/**
 * The last `repolice push` of a repository.
 */
export type LastPush = { at: string, now: string, commit: string, };

/**
 * Who gets a wrong result from a checked report. The most important one is first.
 */
export type Level = "user" | "conflict" | "later";

/**
 * The level in the query string of the list.
 */
export type LevelFind = "user" | "conflict" | "later" | "unknown";

/**
 * One part of the list, and the sums of all the reports that have the text of the search.
 */
export type List = { sums: ReadonlyArray<Sum>, rows: ReadonlyArray<ReportRow>, page: number, pageSize: number, };

/**
 * What the person looks at: the query string of the list. An absent or empty one is no filter.
 */
export type Look = { 
/**
 * Only this queue.
 */
queue?: string | null | undefined, 
/**
 * Only the jobs with this name.
 */
name?: string | null | undefined, 
/**
 * Only the jobs in this state.
 */
state?: State | null | undefined, 
/**
 * Only the jobs that have this text.
 */
find?: string | null | undefined, 
/**
 * The part of the list: the first one is 1.
 */
page?: number | null | undefined, };

/**
 * The query string of a page that has only the repository.
 */
export type Of = { repository?: string | null | undefined, };

/**
 * `checks`: each rule and package, and where it is in each stage.
 */
export type OverviewProps = { email: string, repositories: ReadonlyArray<string>, checks: ReadonlyArray<CheckOf>, lastPush: LastPush | null | undefined, sums: ReadonlyArray<Sum>, of: Of, };

/**
 * The query string of the page of a package.
 */
export type PackageFind = { repository: string, package: string, };

/**
 * What repolice knows of a check, for the page of its package.
 */
export type PackageLook = { check: CheckOf, last: LastLook | null | undefined, 
/**
 * With none, it waits for no look, and no AI does one.
 */
because: Because | null | undefined, 
/**
 * When the package or the rule changed.
 */
changedAt: string, };

/**
 * `looks`: one for each rule. `sums`: the reports of the package, also the archived ones. `now`: the time of the answer.
 */
export type PackageProps = { email: string, repositories: ReadonlyArray<string>, now: string, looks: ReadonlyArray<PackageLook>, sums: ReadonlyArray<Sum>, of: PackageFind, };

/**
 * Stops or starts a queue. It is the only control of a person: ADR 1.
 */
export type PauseQueue = { queue: string, stop: boolean, };

/**
 * A queue, and if it is stopped.
 */
export type Queue = { 
/**
 * Its name.
 */
name: string, 
/**
 * If a person stopped it.
 */
isPaused: boolean, };

/**
 * `need_look`: the checks that wait for a suspect look. They have no job.
 */
export type QueueProps = { email: string, repositories: ReadonlyArray<string>, needLook: number, board: Board, look: Look, };

export type ReportProps = { email: string, repositories: ReadonlyArray<string>, report: Finding, };

/**
 * A report in the list.
 */
export type ReportRow = { id: number, repository: string, package: string, rule: string, file: string, code: string, fact: string, verdict: Verdict, 
/**
 * Only of a checked report. With none, it is not known yet: the next review gives it.
 */
level: Level | null | undefined, 
/**
 * With none, it is in no open task.
 */
waits: Waits | null | undefined, 
/**
 * If it can be corrected already: it is right, the code or the rule changed after its last review, and no look read it yet.
 */
outdated: boolean, };

export type ReportsProps = { email: string, repositories: ReadonlyArray<string>, list: List, find: Find, };

/**
 * A repository in the list.
 */
export type Repository = { name: string, 
/**
 * If a person stopped its queue.
 */
isPaused: boolean, 
/**
 * The checks that wait for a suspect look. Each look is a task that an AI gets when it asks.
 */
needLook: number, 
/**
 * The tasks that have no end.
 */
openTasks: number, };

/**
 * What one review says of a report.
 */
export type Review = { verdict: Verdict, level: Level | null | undefined, why: string, 
/**
 * The model that did it, when the queue still knows it.
 */
model: string | null | undefined, };

/**
 * A job in the list.
 */
export type Row = { 
/**
 * Its number.
 */
id: number, 
/**
 * The name of its queue.
 */
queue: string, 
/**
 * What kind of job it is.
 */
name: string, 
/**
 * Where it is.
 */
state: State, 
/**
 * The start of its data, in one line.
 */
data: string, 
/**
 * Why the last attempt failed.
 */
error: string | null | undefined, 
/**
 * The worker that took it last.
 */
worker: string | null | undefined, 
/**
 * How many times a worker took it.
 */
attempts: number, 
/**
 * When it came.
 */
addedAt: string, 
/**
 * When a worker took it last.
 */
takenAt: string | null | undefined, 
/**
 * When it ended.
 */
finishedAt: string | null | undefined, };

/**
 * The endings that a person looks at.
 */
export type Show = "failed" | "ok" | "empty" | "refused" | "invalid" | "error";

export type SignOut = Record<string, never>;

/**
 * How fast the jobs end.
 */
export type Speed = { 
/**
 * The jobs that end in a second now. `None`: none ended in the last 15 minutes.
 */
perSecond: number | null | undefined, 
/**
 * Half of the jobs that completed in the last day ran for less than this.
 */
medianSeconds: number | null | undefined, 
/**
 * 95 % of them ran for less than this.
 */
slowSeconds: number | null | undefined, 
/**
 * How long the oldest job waits.
 */
oldestWaitingSeconds: number | null | undefined, };

/**
 * Where a job is: `State` of `job-queue`, in JSON.
 */
export type State = "active" | "waiting" | "paused" | "completed" | "failed";

/**
 * Where a check is in one stage of the work. `waits`: an AI must do it. `runs`: an AI does it now. `done`: nothing is left in this stage.
 */
export type Step = "waits" | "runs" | "done";

/**
 * How many reports there are with the same package, sentence of a rule, verdict, level and next step.
 */
export type Sum = { repository: string, package: string, rule: string, 
/**
 * The first sentence of the place in the rule: the models quote more or less of the text after it.
 */
sentence: string, verdict: Verdict, level: Level | null | undefined, waits: Waits | null | undefined, 
/**
 * If repolice does not look at the package with the rule now.
 */
archived: boolean, 
/**
 * If they can be corrected already: they are right, the code or the rule changed after their last review, and no look read it yet.
 */
outdated: boolean, count: number, };

/**
 * What the last review says of a report.
 */
export type Verdict = "initial" | "right" | "wrong" | "closed";

/**
 * What a report waits for. It comes from the open tasks of the queue, and no table has it.
 */
export type Waits = "first" | "second" | "decision";

export type WelcomeProps = { signIn: string, };

const parsers = parse.buildParsers<{
  ActivityProps: ActivityProps;
  AuthorizeProps: AuthorizeProps;
  CallFind: CallFind;
  ConnectProps: ConnectProps;
  ErrorProps: ErrorProps;
  Find: Find;
  HomeProps: HomeProps;
  JobPath: JobPath;
  JobProps: JobProps;
  Look: Look;
  Of: Of;
  OverviewProps: OverviewProps;
  PackageFind: PackageFind;
  PackageProps: PackageProps;
  PauseQueue: PauseQueue;
  QueueProps: QueueProps;
  ReportProps: ReportProps;
  ReportsProps: ReportsProps;
  SignOut: SignOut;
  WelcomeProps: WelcomeProps;
}>();

/** The declaration of the web app: the props of each component, each page and each action. */
export const declaration = {
  components: {
    "Home": parsers.HomeProps,
    "Queue": parsers.QueueProps,
    "Job": parsers.JobProps,
    "Overview": parsers.OverviewProps,
    "Package": parsers.PackageProps,
    "Reports": parsers.ReportsProps,
    "Report": parsers.ReportProps,
    "Activity": parsers.ActivityProps,
    "Connect": parsers.ConnectProps,
    "Welcome": parsers.WelcomeProps,
    "Error": parsers.ErrorProps,
    "Authorize": parsers.AuthorizeProps,
  },
  pages: {
    "/queue": { component: "Queue", search: parsers.Look },
    "/jobs/{id}": { component: "Job", params: parsers.JobPath },
    "/": { component: "Home" },
    "/overview": { component: "Overview", search: parsers.Of },
    "/package": { component: "Package", search: parsers.PackageFind },
    "/reports": { component: "Reports", search: parsers.Find },
    "/reports/{id}": { component: "Report", params: parsers.JobPath },
    "/activity": { component: "Activity", search: parsers.CallFind },
    "/connect": { component: "Connect", search: parsers.Of },
  },
  actions: {
    "/actions/queue/pause": parsers.PauseQueue,
    "/actions/sign-out": parsers.SignOut,
  },
} as const;
