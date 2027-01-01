// Written by ./contract.sh from crates/repolice-server/src/pages.rs. Do not edit.
import parse from "../generated/parser.js";

/**
 * What a client asks of the person. `local`: the client is on the computer of the person.
 */
export type AuthorizeProps = { client: string, redirectHost: string, local: boolean, handle: string, };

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
 * The names of all the queues, for the filter.
 */
queueNames: ReadonlyArray<string>, 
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

export type ConnectProps = { email: string, mcp: string, };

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

export type ErrorProps = { status: number, message: string, };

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

export type JobPath = { id: number, };

export type JobProps = { email: string, job: Job, };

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

export type QueueProps = { email: string, board: Board, look: Look, };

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

export type WelcomeProps = { signIn: string, };

const parsers = parse.buildParsers<{
  AuthorizeProps: AuthorizeProps;
  ConnectProps: ConnectProps;
  ErrorProps: ErrorProps;
  JobPath: JobPath;
  JobProps: JobProps;
  Look: Look;
  PauseQueue: PauseQueue;
  QueueProps: QueueProps;
  SignOut: SignOut;
  WelcomeProps: WelcomeProps;
}>();

/** The declaration of the web app: the props of each component, each page and each action. */
export const declaration = {
  components: {
    "Queue": parsers.QueueProps,
    "Job": parsers.JobProps,
    "Connect": parsers.ConnectProps,
    "Welcome": parsers.WelcomeProps,
    "Error": parsers.ErrorProps,
    "Authorize": parsers.AuthorizeProps,
  },
  pages: {
    "/": { component: "Queue", search: parsers.Look },
    "/jobs/{id}": { component: "Job", params: parsers.JobPath },
    "/connect": { component: "Connect" },
  },
  actions: {
    "/actions/queue/pause": parsers.PauseQueue,
    "/actions/sign-out": parsers.SignOut,
  },
} as const;
