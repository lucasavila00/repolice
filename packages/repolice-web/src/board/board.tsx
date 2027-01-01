// The page of a queue, like Bull Board. It knows a queue, a name, a state and JSON, and not what a job means. The app gives it
// the data, the links and what the button of a queue does.
import { Button, Empty, Input, LayerCard, LinkButton, Meter, Pagination, Select, Table, Tabs } from "@cloudflare/kumo";
import { type MouseEvent, type ReactNode, Suspense, lazy } from "react";

import type { Board as BoardData, Look, Queue, Row, State } from "../contract.ts";
import { STATES, StateBadge } from "./state.tsx";
import { about, ago, between, long, moment, perHour, thousands } from "./texts.ts";

const EndedChart = lazy(() => import("./chart.tsx"));

/** The address and the click of a link. */
export interface LinkTo {
  readonly href: string;
  readonly onClick: (event: MouseEvent<HTMLAnchorElement>) => void;
}

export interface BoardProps {
  readonly board: BoardData;
  readonly look: Look;
  readonly isDark: boolean;
  /** The link to the same list with another look. */
  readonly linkTo: (look: Look) => LinkTo;
  readonly linkToJob: (id: number) => LinkTo;
  /** Shows the list with another look. */
  readonly onLook: (look: Look) => void;
  /** Stops or starts a queue. */
  readonly onPause: (queue: string, stop: boolean) => void;
  /** A queue stops or starts now. */
  readonly isPausing: boolean;
}

/** The name of "no filter" in a select. */
const ALL = "";
const STATE_NAMES: readonly State[] = ["active", "waiting", "paused", "completed", "failed"];

function Filters({ board, look, onLook }: Pick<BoardProps, "board" | "look" | "onLook">) {
  const choice = (label: string, all: string, names: readonly string[], now: string, pick: (name: string) => void) => (
    <Select
      label={label}
      className="min-w-44 upto640:w-full"
      items={[{ value: ALL, label: all }, ...names.map((name) => ({ value: name, label: name }))]}
      value={now}
      onValueChange={(name) => pick(name ?? ALL)}
    />
  );
  return (
    <form
      className="flex flex-wrap items-end gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        const find = new FormData(event.currentTarget).get("find");
        onLook({ ...look, find: typeof find === "string" ? find : null, page: null });
      }}
    >
      {choice("Queue", "All queues", board.queueNames, look.queue ?? ALL, (queue) =>
        // Another queue can have other names.
        onLook({ ...look, queue, name: null, page: null }),
      )}
      {choice("Name", "All names", board.jobNames, look.name ?? ALL, (name) => onLook({ ...look, name, page: null }))}
      <div className="min-w-60 flex-1">
        <Input
          key={look.find ?? ""}
          label="Search"
          type="search"
          name="find"
          defaultValue={look.find ?? ""}
          placeholder="Key, JSON, worker or error"
          className="w-full"
        />
      </div>
      <Button type="submit" variant="primary">
        Search
      </Button>
    </form>
  );
}

/** A queue with its one button. */
function Control({ queue, onPause, isPausing }: { readonly queue: Queue } & Pick<BoardProps, "onPause" | "isPausing">) {
  const { name, isPaused } = queue;
  return (
    <LayerCard className={`flex flex-wrap items-center gap-3 py-2 pr-2 pl-4 ${isPaused ? "ring-kumo-warning" : ""}`}>
      <strong className="wrap-anywhere">{name}</strong>
      <span className="min-w-40 flex-1 text-kumo-subtle">
        {isPaused ? "Paused. Workers get no new jobs, and end those that they have." : "Running"}
      </span>
      <Button
        variant={isPaused ? "primary" : "secondary"}
        disabled={isPausing}
        aria-label={`${isPaused ? "Resume" : "Pause"} ${name}`}
        onClick={() => onPause(name, !isPaused)}
      >
        {isPaused ? "Resume" : "Pause"}
      </Button>
    </LayerCard>
  );
}

function Tile({
  label,
  value,
  children,
}: {
  readonly label: string;
  readonly value: string;
  readonly children: ReactNode;
}) {
  return (
    <LayerCard className="flex flex-col gap-1 p-4">
      <span className="text-kumo-subtle">{label}</span>
      <strong className="text-[24px] leading-8 font-semibold tabular-nums">{value}</strong>
      <span className="text-[13px] text-kumo-subtle">{children}</span>
    </LayerCard>
  );
}

function TimeLeft({
  open,
  paused,
  perSecond,
}: {
  readonly open: number;
  readonly paused: number;
  readonly perSecond: number | null | undefined;
}) {
  const tile = (value: string, text: string) => (
    <Tile label="Time left" value={value}>
      {text}
    </Tile>
  );
  if (open === 0) return tile("–", paused > 0 ? `${thousands(paused)} paused` : "No open jobs");
  if (perSecond == null) return tile("–", "No job ended in the last 15 minutes");
  const without = paused > 0 ? `, without ${thousands(paused)} paused` : "";
  return tile(`≈ ${about(open / perSecond)}`, `${thousands(open)} open, at the speed of now${without}`);
}

function Numbers({
  board: { speed },
  count,
  all,
}: {
  readonly board: BoardData;
  readonly count: (state: State) => number;
  readonly all: number;
}) {
  const ended = count("completed") + count("failed");
  const percent = all === 0 ? 0 : Math.floor((ended * 100) / all);
  const time = (seconds: number | null | undefined): string => (seconds == null ? "–" : long(seconds));
  return (
    <div className="grid grid-cols-[repeat(auto-fit,minmax(min(12.5rem,45%),1fr))] gap-3">
      <LayerCard className="flex flex-col gap-1 p-4">
        <Meter label="Done" showValue={false} value={percent} />
        <strong className="text-[24px] leading-8 font-semibold tabular-nums">{percent}%</strong>
        <span className="text-[13px] text-kumo-subtle">
          {thousands(ended)} of {thousands(all)}
        </span>
      </LayerCard>
      <TimeLeft open={count("active") + count("waiting")} paused={count("paused")} perSecond={speed.perSecond} />
      <Tile label="Speed" value={speed.perSecond == null ? "–" : `${perHour(speed.perSecond)} / hour`}>
        Jobs that ended, last 15 minutes
      </Tile>
      <Tile label="Run time" value={time(speed.medianSeconds)}>
        {speed.slowSeconds == null ? "Median, last 24 hours" : `Median. 95% are under ${long(speed.slowSeconds)}`}
      </Tile>
      <Tile label="Oldest waiting" value={time(speed.oldestWaitingSeconds)}>
        Since it was added
      </Tile>
    </div>
  );
}

/** How long a job ran, runs or waits. */
function RowTime({ job: { state, addedAt, takenAt, finishedAt }, now }: { readonly job: Row; readonly now: string }) {
  if (finishedAt != null) {
    return (
      <span title={moment(finishedAt)}>
        {takenAt != null && (
          <>
            ran {long(between(takenAt, finishedAt))}
            <br />
          </>
        )}
        <span className="text-kumo-subtle">{ago(finishedAt, now)}</span>
      </span>
    );
  }
  if (state === "active" && takenAt != null)
    return <span title={moment(takenAt)}>runs {long(between(takenAt, now))}</span>;
  return <span title={moment(addedAt)}>waits {long(between(addedAt, now))}</span>;
}

function Jobs({ board, linkToJob }: Pick<BoardProps, "board" | "linkToJob">) {
  return (
    <LayerCard className="overflow-x-auto">
      <Table>
        <Table.Header>
          <Table.Row>
            <Table.Head>Job</Table.Head>
            <Table.Head>State</Table.Head>
            <Table.Head>Data</Table.Head>
            <Table.Head>Worker</Table.Head>
            <Table.Head className="text-right">Attempts</Table.Head>
            <Table.Head className="text-right">Time</Table.Head>
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {board.jobs.map((job) => (
            <Table.Row key={job.id} className="align-top">
              <Table.Cell className="whitespace-nowrap">
                <LinkButton variant="ghost" size="sm" className="-ml-2 font-semibold" {...linkToJob(job.id)}>
                  #{job.id} {job.name}
                </LinkButton>
                <div className="text-[13px] text-kumo-subtle">{job.queue}</div>
              </Table.Cell>
              <Table.Cell>
                <StateBadge state={job.state} />
              </Table.Cell>
              <Table.Cell className="min-w-80 font-code text-[12px] leading-5 wrap-anywhere">
                {job.data}
                {job.error != null && <div className="line-clamp-3 font-app text-kumo-danger">{job.error}</div>}
              </Table.Cell>
              <Table.Cell>{job.worker ?? "–"}</Table.Cell>
              <Table.Cell className="text-right tabular-nums">{job.attempts}</Table.Cell>
              <Table.Cell className="text-right whitespace-nowrap tabular-nums">
                <RowTime job={job} now={board.now} />
              </Table.Cell>
            </Table.Row>
          ))}
        </Table.Body>
      </Table>
    </LayerCard>
  );
}

export function Board({ board, look, isDark, linkTo, linkToJob, onLook, onPause, isPausing }: BoardProps) {
  const count = (state: State): number => board.counts.find((one) => one.state === state)?.count ?? 0;
  const all = board.counts.reduce((sum, one) => sum + one.count, 0);
  const shown = look.state == null ? all : count(look.state);
  const tab = (value: State | "all", word: string, total: number) => ({
    value,
    label: (
      <span>
        {word} <span className="text-kumo-subtle tabular-nums">{thousands(total)}</span>
      </span>
    ),
    nativeButton: false,
    // oxlint-disable-next-line jsx-a11y/anchor-has-content -- the tab puts its label in it
    render: <a {...linkTo({ ...look, state: value === "all" ? null : value, page: null })} />,
  });
  return (
    <>
      <Filters board={board} look={look} onLook={onLook} />
      {board.queues.map((queue) => (
        <Control key={queue.name} queue={queue} onPause={onPause} isPausing={isPausing} />
      ))}
      <Numbers board={board} count={count} all={all} />
      <LayerCard className="flex flex-col gap-3 p-4">
        <span className="flex flex-wrap justify-between gap-x-4 text-kumo-subtle">
          <span>Jobs that ended, each 5 minutes</span>
          {/* The time of the numbers: a person sees when they stop. */}
          <span className="tabular-nums">At {moment(board.now)}</span>
        </span>
        {board.ended.some((slot) => slot.completed + slot.failed > 0) ? (
          <Suspense fallback={<div className="h-[212px]" />}>
            <EndedChart ended={board.ended} isDark={isDark} />
          </Suspense>
        ) : (
          <span>No job ended in the last two hours.</span>
        )}
      </LayerCard>
      <Tabs
        variant="underline"
        aria-label="State"
        value={look.state ?? "all"}
        listClassName="h-9.5 px-0.5 pt-2"
        tabs={[tab("all", "All", all), ...STATE_NAMES.map((state) => tab(state, STATES[state].word, count(state)))]}
      />
      {board.jobs.length === 0 ? (
        <Empty title="No jobs here" />
      ) : (
        <>
          <Jobs board={board} linkToJob={linkToJob} />
          <Pagination
            page={board.page}
            perPage={board.pageSize}
            totalCount={shown}
            setPage={(page) => onLook({ ...look, page })}
          />
        </>
      )}
    </>
  );
}
