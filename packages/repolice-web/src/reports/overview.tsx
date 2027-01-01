// The overview of a repository: where the reports are, and how many were right.
import type { Capabilities } from "@beff/diy";
import { Empty, LayerCard, Text } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import { Tile } from "../board/tile.tsx";
import { thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import type { Of, Sum } from "../contract.ts";
import { Breakdown, Legend } from "./breakdown.tsx";
import { Heatmap } from "./heatmap.tsx";
import { counts, groups, open, packageKey, rightPercent, sentenceKey } from "./verdict.tsx";

const TILE = "rounded-xl text-kumo-default no-underline hover:outline-2 hover:outline-kumo-brand";

function Part({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <LayerCard className="flex min-w-0 flex-col gap-4 p-4">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      {children}
    </LayerCard>
  );
}

export function Overview({
  capabilities,
  sums,
  of,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly sums: readonly Sum[];
  readonly of: Of;
  readonly isDark: boolean;
}) {
  if (sums.length === 0) {
    return <Empty title="No reports yet" description="An AI adds them when it does the suspect tasks of the queue." />;
  }
  const all = counts(sums);
  const percent = rightPercent(all);
  const reviewed = all.right + all.closed + all.wrong;
  const withOpen = groups(sums, packageKey).filter((group) => open(counts(group)) > 0).length;
  return (
    <>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(12.5rem,45%),1fr))] gap-3">
        <InertiaLink capabilities={capabilities} to="/reports" search={{ ...of, verdict: "right" }} className={TILE}>
          <Tile label="Checked reports" value={thousands(all.right)}>
            The code breaks the rule
          </Tile>
        </InertiaLink>
        <InertiaLink capabilities={capabilities} to="/reports" search={{ ...of, verdict: "initial" }} className={TILE}>
          <Tile label="Not reviewed" value={thousands(all.initial)}>
            A review says if they are right
          </Tile>
        </InertiaLink>
        <Tile label="Were right" value={percent == null ? "–" : `${String(percent)}%`}>
          {reviewed === 0 ? "No report has a review" : `Of ${thousands(reviewed)} reviewed reports`}
        </Tile>
        <Tile label="Packages" value={thousands(withOpen)}>
          With an open report
        </Tile>
      </div>
      <Part title="Where the open reports are">
        {open(all) === 0 ? (
          <span>No report is open.</span>
        ) : (
          <Heatmap capabilities={capabilities} sums={sums} isDark={isDark} />
        )}
      </Part>
      <div className="px-4 pt-2">
        <Legend of={all} isDark={isDark} />
      </div>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(30rem,100%),1fr))] gap-4">
        <Part title="Rules">
          <Breakdown
            capabilities={capabilities}
            isDark={isDark}
            lines={groups(sums, sentenceKey).flatMap((group) =>
              group.slice(0, 1).map(({ rule, sentence }) => ({
                key: `${rule} ${sentence}`,
                name: sentence,
                below: rule,
                find: { ...of, rule, sentence },
                sums: group,
              })),
            )}
          />
        </Part>
        <Part title="Packages">
          <Breakdown
            capabilities={capabilities}
            isDark={isDark}
            lines={groups(sums, packageKey).flatMap((group) =>
              group.slice(0, 1).map(({ repository, package: name }) => ({
                key: name,
                name,
                find: { repository, package: name },
                sums: group,
              })),
            )}
          />
        </Part>
      </div>
    </>
  );
}
