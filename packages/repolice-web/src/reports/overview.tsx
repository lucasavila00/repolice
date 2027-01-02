// The overview of a repository: what to correct, where the work is, where the reports are, and how many were right.
import type { Capabilities } from "@beff/diy";
import { Empty, LayerCard, Text } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import { Tile } from "../board/tile.tsx";
import { ago, moment, thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, LastPush, Of, Sum } from "../contract.ts";
import { Breakdown, Legend } from "./breakdown.tsx";
import { Heatmap } from "./heatmap.tsx";
import { Remaining } from "./remaining.tsx";
import {
  LEVEL_FINDS,
  STEPS,
  WAITS,
  counts,
  groups,
  levelOf,
  levelWords,
  open,
  rightPercent,
  sentenceKey,
  total,
} from "./verdict.tsx";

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

/** A phone has no place for the long texts: all the numbers must be there with no scroll. */
const NOT_ON_A_PHONE = "upto640:hidden";

/** Numbers in one row. On a phone they are in two columns. */
function Group({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      <div className="grid grid-cols-4 gap-3 upto640:grid-cols-2 upto640:gap-2">{children}</div>
    </section>
  );
}

/** When the last push was, and its commit. */
export function Pushed({ repository, last }: { readonly repository: string; readonly last: LastPush }) {
  return (
    <span>
      Last push: <strong>{ago(last.at, last.now)}</strong> ({moment(last.at)}), commit{" "}
      <a className="font-mono text-kumo-link underline" href={`https://github.com/${repository}/commit/${last.commit}`}>
        {last.commit.slice(0, 7)}
      </a>
    </span>
  );
}

export function Overview({
  capabilities,
  checks,
  sums,
  of,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  /** Each pair of a rule and a package. */
  readonly checks: readonly CheckOf[];
  readonly sums: readonly Sum[];
  readonly of: Of;
  readonly isDark: boolean;
}) {
  const all = counts(sums);
  const percent = rightPercent(all);
  const count = (is: (sum: Sum) => boolean): number => total(counts(sums.filter(is)));
  const work = (
    <>
      <Group title="Where the work is">
        {/* These are no reports yet: the queue has their number too. */}
        <InertiaLink capabilities={capabilities} to="/queue" search={{ queue: of.repository }} className={TILE}>
          <Tile label="Waits for a look" value={thousands(checks.filter(({ look }) => look !== "done").length)}>
            <span className={NOT_ON_A_PHONE}>A rule and a package that are new, or that changed</span>
          </Tile>
        </InertiaLink>
        {STEPS.map((waits) => (
          <InertiaLink key={waits} capabilities={capabilities} to="/reports" search={{ ...of, waits }} className={TILE}>
            <Tile label={WAITS[waits][0]} value={thousands(count((sum) => sum.waits === waits))}>
              <span className={NOT_ON_A_PHONE}>{WAITS[waits][1]}</span>
            </Tile>
          </InertiaLink>
        ))}
      </Group>
      {checks.length > 0 && (
        <Part title="The remaining work">
          <Remaining capabilities={capabilities} repository={of.repository ?? ""} checks={checks} sums={sums} />
        </Part>
      )}
    </>
  );
  if (sums.length === 0) {
    return (
      <>
        {work}
        <Empty title="No reports yet" description="They come when an AI looks at the packages." />
      </>
    );
  }
  return (
    <>
      <Group title="What to correct now">
        {LEVEL_FINDS.map((level) => {
          const here = count((sum) => sum.verdict === "right" && (sum.level ?? "unknown") === level);
          const [name, text] = levelWords(levelOf(level));
          return (
            <InertiaLink
              key={level}
              capabilities={capabilities}
              to="/reports"
              search={{ ...of, verdict: "right", level }}
              className={TILE}
            >
              <Tile label={name} value={thousands(here)} isUrgent={level === "user" && here > 0}>
                <span className={NOT_ON_A_PHONE}>{text}</span>
              </Tile>
            </InertiaLink>
          );
        })}
      </Group>
      {work}
      <Part title="Where the open reports are">
        {open(all) === 0 ? (
          <span>No report is open.</span>
        ) : (
          <Heatmap capabilities={capabilities} sums={sums} isDark={isDark} />
        )}
      </Part>
      <Part title="How good each rule is">
        {percent != null && (
          <span>
            {percent}% of the {thousands(all.right + all.closed + all.wrong)} reviewed reports were right.
          </span>
        )}
        <Legend of={all} isDark={isDark} />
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
    </>
  );
}
