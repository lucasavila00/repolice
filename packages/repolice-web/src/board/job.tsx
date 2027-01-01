// The page of one job.
import { LayerCard, Text } from "@cloudflare/kumo";
import { PageHeader } from "aula-ui/page-header";
import type { ReactNode } from "react";

import type { Job as JobData } from "../contract.ts";
import { JsonTree } from "./json-tree.tsx";
import { StateBadge } from "./state.tsx";
import { ago, between, long, moment } from "./texts.ts";

function Fact({
  label,
  wide,
  children,
}: {
  readonly label: string;
  readonly wide?: true | null | undefined;
  readonly children: ReactNode;
}) {
  return (
    <div className={`flex flex-col gap-0.5 ${wide === true ? "col-span-full" : ""}`}>
      <dt className="text-kumo-subtle">{label}</dt>
      <dd className="m-0 wrap-anywhere">{children}</dd>
    </div>
  );
}

function Part({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      {children}
    </section>
  );
}

export function Job({ job }: { readonly job: JobData }) {
  const { row, now } = job;
  const { takenAt, finishedAt } = row;
  const time = (at: string, about: string) => (
    <>
      {moment(at)} <span className="text-kumo-subtle">({about})</span>
    </>
  );
  return (
    <>
      <PageHeader title={`#${String(row.id)} ${row.name}`} tag={<StateBadge state={row.state} />} />
      <LayerCard className="p-4">
        <dl className="m-0 grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-4">
          <Fact label="Key" wide>
            <code className="font-code text-[13px]">{job.key}</code>
          </Fact>
          <Fact label="Queue">{row.queue}</Fact>
          <Fact label="Group">{job.group === "" ? "–" : job.group}</Fact>
          <Fact label="Worker">{row.worker ?? "–"}</Fact>
          <Fact label="Attempts">{row.attempts}</Fact>
          <Fact label="Priority">{job.priority}</Fact>
          <Fact label="Added">{time(row.addedAt, ago(row.addedAt, now))}</Fact>
          {takenAt != null && (
            <Fact label="Taken">{time(takenAt, `after ${long(between(row.addedAt, takenAt))}`)}</Fact>
          )}
          {finishedAt != null && (
            <Fact label="Ended">
              {takenAt == null ? moment(finishedAt) : time(finishedAt, `ran ${long(between(takenAt, finishedAt))}`)}
            </Fact>
          )}
          {job.lockedUntil != null && <Fact label="Locked until">{moment(job.lockedUntil)}</Fact>}
        </dl>
      </LayerCard>
      {row.error != null && (
        <Part title="Error">
          <LayerCard className="p-4 font-code text-[13px] leading-6 wrap-anywhere whitespace-pre-wrap text-kumo-danger">
            {row.error}
          </LayerCard>
        </Part>
      )}
      <Part title="Data">
        <JsonTree value={job.data} />
      </Part>
      {job.hasResult && (
        <Part title="Result">
          <JsonTree value={job.result} />
        </Part>
      )}
    </>
  );
}
