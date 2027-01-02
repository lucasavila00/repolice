// The overview of one package: for each rule, when the last look was and what it gave. It lists no report: a number opens the list.
import type { Capabilities } from "@beff/diy";
import { Badge, LayerCard, Table } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";
import { PageHeader } from "aula-ui/page-header";

import { ago, moment, thousands } from "../board/texts.ts";
import { Tile } from "../board/tile.tsx";
import type { AppInertia } from "../capabilities.ts";
import { CodeText } from "../code-text.tsx";
import type { Because, Find, PackageFind, PackageLook, Sum } from "../contract.ts";
import { Breakdown } from "./breakdown.tsx";
import { commit, history } from "./github.ts";
import { Part, TILE } from "./part.tsx";
import { LEVEL_FINDS, OUTDATED, counts, groups, levelOf, levelWords, sentenceKey, total } from "./verdict.tsx";

/** The parts of the reports. Each report is in one of them. */
const PARTS: readonly (readonly [name: string, text: string, find: Find])[] = [
  ["To correct", "They are right in the code of now.", { verdict: "right", outdated: false }],
  [OUTDATED[0], OUTDATED[1], { verdict: "right", outdated: true }],
  ["Not reviewed", "An AI found them, and the reviews did not end.", { verdict: "initial" }],
  ["Closed", "They were right, and the code is correct now.", { verdict: "closed" }],
  ["Wrong", "The reviews say that they were never true.", { verdict: "wrong" }],
];

const BECAUSE: Readonly<Record<Because, (when: string) => string>> = {
  new: () => "It had no look yet.",
  rule: (when) => `The rule changed ${when}.`,
  code: (when) => `The code changed ${when}.`,
  full: () => "A look at all the code is due.",
};

const NUMBER = "text-right tabular-nums";

const countOf = (sums: readonly Sum[], { verdict, outdated }: Find): number =>
  total(counts(sums.filter((sum) => sum.verdict === verdict && (outdated == null || sum.outdated === outdated))));

/** If the last look read the code of now. */
function State({ look: { check, because, changedAt }, now }: { readonly look: PackageLook; readonly now: string }) {
  if (because == null) {
    return <Badge variant="success">Up to date</Badge>;
  }
  return (
    <span className="flex flex-col items-start gap-1">
      <Badge variant={check.look === "runs" ? "info" : "warning"}>
        {check.look === "runs" ? "An AI looks at it now" : "Waits for a look"}
      </Badge>
      <span className="text-[13px] text-kumo-subtle">{BECAUSE[because](ago(changedAt, now))}</span>
    </span>
  );
}

export function Package({
  capabilities,
  now,
  looks,
  sums: all,
  of,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly now: string;
  /** One for each rule. */
  readonly looks: readonly PackageLook[];
  readonly sums: readonly Sum[];
  readonly of: PackageFind;
  readonly isDark: boolean;
}) {
  const isArchive = looks.length === 0;
  const sums = all.filter(({ archived }) => archived === isArchive);
  const archived = isArchive || null;
  const right = sums.filter(({ verdict }) => verdict === "right");
  const waiting = looks.filter(({ because }) => because != null).length;
  return (
    <>
      <PageHeader
        title={of.package}
        tag={isArchive ? <Badge variant="neutral">Archived</Badge> : null}
        below={
          <a
            href={history(of.repository, of.package)}
            target="_blank"
            rel="noopener noreferrer"
            className="text-kumo-link underline"
          >
            Its changes on GitHub
          </a>
        }
      />
      <div className="grid grid-cols-5 gap-3 upto640:grid-cols-2 upto640:gap-2">
        {PARTS.map(([name, text, find]) => (
          <InertiaLink
            key={name}
            capabilities={capabilities}
            to="/reports"
            search={{ ...of, ...find, archived }}
            className={TILE}
          >
            <Tile label={name} value={thousands(countOf(sums, find))}>
              {text}
            </Tile>
          </InertiaLink>
        ))}
      </div>
      {isArchive ? (
        <span>repolice does not look at this package now.</span>
      ) : (
        <Part
          title={
            waiting === 0
              ? "Each rule read the code of now"
              : `${thousands(waiting)} of ${thousands(looks.length)} rules did not read the code of now`
          }
        >
          <div className="overflow-x-auto">
            <Table>
              <Table.Header>
                <Table.Row>
                  <Table.Head>Rule</Table.Head>
                  <Table.Head>Last look</Table.Head>
                  <Table.Head>Now</Table.Head>
                  {PARTS.map(([name]) => (
                    <Table.Head key={name} className="text-right">
                      {name}
                    </Table.Head>
                  ))}
                </Table.Row>
              </Table.Header>
              <Table.Body>
                {looks.map((look) => {
                  const { rule } = look.check;
                  const here = sums.filter((sum) => sum.rule === rule);
                  return (
                    <Table.Row key={rule}>
                      <Table.Cell className="font-medium whitespace-nowrap">{rule}</Table.Cell>
                      <Table.Cell className="whitespace-nowrap">
                        {look.last == null ? (
                          "None"
                        ) : (
                          <span title={moment(look.last.at)}>
                            {ago(look.last.at, now)}, at{" "}
                            <a
                              href={commit(of.repository, look.last.commit)}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="font-mono text-kumo-link underline"
                            >
                              {look.last.commit.slice(0, 7)}
                            </a>
                          </span>
                        )}
                      </Table.Cell>
                      <Table.Cell>
                        <State look={look} now={now} />
                      </Table.Cell>
                      {PARTS.map(([name, , find]) => {
                        const count = countOf(here, find);
                        return (
                          <Table.Cell key={name} className={NUMBER}>
                            {count === 0 ? (
                              <span className="text-kumo-subtle">0</span>
                            ) : (
                              <InertiaLink
                                capabilities={capabilities}
                                to="/reports"
                                search={{ ...of, rule, ...find }}
                                className="font-semibold text-kumo-link underline"
                              >
                                {thousands(count)}
                              </InertiaLink>
                            )}
                          </Table.Cell>
                        );
                      })}
                    </Table.Row>
                  );
                })}
              </Table.Body>
            </Table>
          </div>
        </Part>
      )}
      {right.length > 0 && (
        <Part title="What is right, by importance">
          <div className="flex flex-wrap gap-x-8 gap-y-2">
            {LEVEL_FINDS.map((level) => (
              <InertiaLink
                key={level}
                capabilities={capabilities}
                to="/reports"
                search={{ ...of, verdict: "right", level }}
                className="text-kumo-default hover:underline"
              >
                <strong className="tabular-nums">
                  {thousands(total(counts(right.filter((sum) => (sum.level ?? "unknown") === level))))}
                </strong>{" "}
                {levelWords(levelOf(level))[0]}
              </InertiaLink>
            ))}
          </div>
        </Part>
      )}
      {sums.length > 0 && (
        <Part title="What was reported">
          <Breakdown
            capabilities={capabilities}
            isDark={isDark}
            lines={groups(sums, sentenceKey).flatMap((group) =>
              group.slice(0, 1).map(({ rule, sentence }) => ({
                key: `${rule} ${sentence}`,
                name: sentence,
                below: rule,
                find: { ...of, rule, sentence, archived },
                sums: group,
              })),
            )}
          />
        </Part>
      )}
      {looks.some(({ last }) => last != null) && (
        <LayerCard className="p-4">
          <details>
            <summary className="cursor-pointer font-semibold">What the last looks say of the package</summary>
            <dl className="m-0 mt-3 flex max-w-4xl flex-col gap-4">
              {looks.map(({ check, last }) =>
                last == null ? null : (
                  <div key={check.rule} className="flex flex-col gap-1">
                    <dt className="font-semibold">{check.rule}</dt>
                    <dd className="m-0 wrap-anywhere">
                      <CodeText text={last.opinion} />
                    </dd>
                  </div>
                ),
              )}
            </dl>
          </details>
        </LayerCard>
      )}
    </>
  );
}
