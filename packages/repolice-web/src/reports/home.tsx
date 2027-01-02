// The home: each repository with its numbers. A person opens one, and the other pages are about it.
import type { Capabilities } from "@beff/diy";
import { Badge, Empty, LayerCard, LinkButton, Table } from "@cloudflare/kumo";
import { InertiaLink, visitLink } from "aula-inertia/react";
import { PageHeader } from "aula-ui/page-header";

import { thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import type { Repository, Sum } from "../contract.ts";
import { Bar, Legend } from "./breakdown.tsx";
import { counts, rightPercent, total } from "./verdict.tsx";

const NUMBER = "text-right tabular-nums";

export function Home({
  capabilities,
  list,
  sums,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly list: readonly Repository[];
  readonly sums: readonly Sum[];
  readonly isDark: boolean;
}) {
  if (list.length === 0) {
    return (
      <Empty
        title="No repositories yet"
        description="An AI adds one when it adds the first checks."
        contents={<LinkButton {...visitLink(capabilities, { to: "/connect" })}>Connect an AI</LinkButton>}
      />
    );
  }
  const rows = list.map((one) => {
    const some = sums.filter(({ repository }) => repository === one.name);
    return { ...one, of: counts(some), disagree: total(counts(some.filter(({ waits }) => waits === "decision"))) };
  });
  const most = Math.max(1, ...rows.map(({ of }) => total(of)));
  return (
    <>
      <PageHeader title="Repositories" />
      <LayerCard className="overflow-x-auto">
        <Table>
          <Table.Header>
            <Table.Row>
              <Table.Head>Repository</Table.Head>
              <Table.Head className="w-1/3 min-w-40">Reports</Table.Head>
              <Table.Head className="text-right">Checked</Table.Head>
              <Table.Head className="text-right">Not reviewed</Table.Head>
              <Table.Head className="text-right">Were right</Table.Head>
              <Table.Head className="text-right">Wait for a look</Table.Head>
              <Table.Head className="text-right">Open tasks</Table.Head>
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {rows.map(({ name, isPaused, needLook, openTasks, of, disagree }) => {
              const percent = rightPercent(of);
              return (
                <Table.Row key={name}>
                  <Table.Cell>
                    <span className="flex flex-wrap items-center gap-2">
                      <InertiaLink
                        capabilities={capabilities}
                        to="/overview"
                        search={{ repository: name }}
                        className="font-semibold whitespace-nowrap text-kumo-default hover:underline"
                      >
                        {name}
                      </InertiaLink>
                      {isPaused && <Badge variant="warning">Paused</Badge>}
                      {disagree > 0 && (
                        <InertiaLink
                          capabilities={capabilities}
                          to="/reports"
                          search={{ repository: name, waits: "decision" }}
                          className="text-[13px] whitespace-nowrap text-kumo-link underline"
                        >
                          Reviews disagree: {thousands(disagree)}
                        </InertiaLink>
                      )}
                    </span>
                  </Table.Cell>
                  <Table.Cell>
                    <Bar of={of} most={most} isDark={isDark} />
                  </Table.Cell>
                  <Table.Cell className={NUMBER}>{thousands(of.right)}</Table.Cell>
                  <Table.Cell className={NUMBER}>{thousands(of.initial)}</Table.Cell>
                  <Table.Cell className={NUMBER}>{percent == null ? "–" : `${String(percent)}%`}</Table.Cell>
                  <Table.Cell className={NUMBER}>{thousands(needLook)}</Table.Cell>
                  <Table.Cell className={NUMBER}>{thousands(openTasks)}</Table.Cell>
                </Table.Row>
              );
            })}
          </Table.Body>
        </Table>
      </LayerCard>
      <div className="px-4">
        <Legend of={counts(sums)} isDark={isDark} />
      </div>
    </>
  );
}
