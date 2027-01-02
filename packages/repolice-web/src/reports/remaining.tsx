// The work as a pipeline: a look gives reports, two reviews check them, and a decision ends what the reviews do not agree on. Each
// stage has one counter, and one part of the grid. Each number counts checks, which are the cells: never the reports in them.
import type { Capabilities } from "@beff/diy";
import { ArrowRightIcon, CheckIcon, EyeIcon, HourglassIcon } from "@phosphor-icons/react";
import { InertiaLink } from "aula-inertia/react";
import { Fragment, type ReactNode } from "react";

import { thousands } from "../board/texts.ts";
import { Tile } from "../board/tile.tsx";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, Sum } from "../contract.ts";
import { CELL, Grid, LINK, Row } from "./grid.tsx";
import { NOT_ON_A_PHONE, Part, TILE } from "./part.tsx";

type Stage = "decision" | "first" | "look" | "second";

/** The colours are the same in the two modes, with their own text. */
const STAGES: readonly (readonly [stage: Stage, name: string, text: string, waits: string])[] = [
  ["look", "1. Look", "An AI searches for problems.", "bg-kumo-contrast/15"],
  ["first", "2. First review", "A model says if each report is right.", "bg-[#c98500] text-[#0b0b0b]"],
  ["second", "3. Second review", "Another model says it too.", "bg-[#2a78d6] text-white"],
  ["decision", "4. Decision", "The reviews do not agree. A stronger model decides.", "bg-[#d55181] text-white"],
];

const RUNS = "bg-kumo-contrast text-kumo-inverse";
const some = (count: number, unit: string): string => `${thousands(count)} ${unit}${count === 1 ? "" : "s"}`;
const totalOf = (sums: readonly Sum[]): number => sums.reduce((sum, { count }) => sum + count, 0);

/** A sign of the grid, and what it says. */
function Key({ look, sign, children }: { readonly look: string; readonly sign: ReactNode; readonly children: string }) {
  return (
    <span className="flex items-center gap-2">
      <span aria-hidden className={`flex size-5 items-center justify-center rounded-sm text-[12px] ${look}`}>
        {sign}
      </span>
      {children}
    </span>
  );
}

export function Remaining({
  capabilities,
  repository,
  checks,
  sums,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly repository: string;
  /** Each pair of a rule and a package. */
  readonly checks: readonly CheckOf[];
  readonly sums: readonly Sum[];
}) {
  const packages = [...new Set(checks.map((check) => check.package))].map((name) => ({ repository, package: name }));
  const rules = [...new Set(checks.map(({ rule }) => rule))];
  const right = sums.filter(({ verdict }) => verdict === "right");
  const arrow = <ArrowRightIcon aria-hidden className="shrink-0 self-center text-kumo-subtle upto640:hidden" />;
  const left = (stage: Stage): readonly CheckOf[] => checks.filter((check) => check[stage] !== "done");
  return (
    <Part title="The remaining work">
      <span>
        Each number is a count of checks. A check is one rule and one package: there are {thousands(checks.length)}. It
        can be in more than one stage, because a package can change while its reports wait.
      </span>
      <div className="flex gap-2 upto640:grid upto640:grid-cols-2">
        {STAGES.map(([stage, name, text]) => {
          const tile = (
            <Tile label={name} value={thousands(left(stage).length)}>
              <span className={NOT_ON_A_PHONE}>
                {text}
                {stage !== "look" && ` ${some(totalOf(sums.filter(({ waits }) => waits === stage)), "report")}.`}
              </span>
            </Tile>
          );
          return (
            <Fragment key={stage}>
              {/* A look has no report yet. */}
              {stage === "look" ? (
                <div className="min-w-0 flex-1">{tile}</div>
              ) : (
                <InertiaLink
                  capabilities={capabilities}
                  to="/reports"
                  search={{ repository, waits: stage }}
                  className={`min-w-0 flex-1 ${TILE}`}
                >
                  {tile}
                </InertiaLink>
              )}
              {arrow}
            </Fragment>
          );
        })}
        <InertiaLink
          capabilities={capabilities}
          to="/reports"
          search={{ repository, verdict: "right" }}
          className={`min-w-0 flex-1 ${TILE}`}
        >
          <Tile label="To correct" value={thousands(new Set(right.map((sum) => `${sum.rule} ${sum.package}`)).size)}>
            <span className={NOT_ON_A_PHONE}>
              The checks with reports that are right. {some(totalOf(right), "report")}.
            </span>
          </Tile>
        </InertiaLink>
      </div>
      <div className="flex flex-wrap gap-x-5 gap-y-2 text-[13px]">
        <Key look="bg-kumo-contrast/15" sign={<HourglassIcon />}>
          Waits
        </Key>
        <Key look={RUNS} sign={<EyeIcon />}>
          An AI does it now
        </Key>
        <Key look="bg-kumo-tint text-kumo-success" sign={<CheckIcon />}>
          The look is done
        </Key>
      </div>
      {checks.length > 0 && (
        <Grid capabilities={capabilities} packages={packages}>
          {STAGES.map(([stage, name, , waits]) => (
            <tbody key={stage}>
              <tr>
                <th
                  scope="rowgroup"
                  className="sticky left-0 bg-kumo-base pt-3 pr-3 pb-1 text-left font-semibold whitespace-nowrap"
                >
                  <span className="flex justify-between gap-3">
                    <span>{name}</span>
                    <span className="tabular-nums">{thousands(left(stage).length)}</span>
                  </span>
                </th>
              </tr>
              {/* A stage with nothing left is only its name and its 0. */}
              {(left(stage).length === 0 ? [] : rules).map((rule) => (
                <Row
                  key={rule}
                  name={
                    <span className="flex justify-between gap-3">
                      <span className="whitespace-nowrap upto640:max-w-28 upto640:truncate">{rule}</span>
                      <span className="tabular-nums">
                        {thousands(left(stage).filter((check) => check.rule === rule).length)}
                      </span>
                    </span>
                  }
                  packages={packages}
                  cell={(of) => {
                    const step = checks.find((one) => one.rule === rule && one.package === of.package)?.[stage];
                    if (step == null || step === "done") {
                      return (
                        <span className={`${CELL} bg-kumo-tint text-kumo-success`}>
                          {step != null && stage === "look" && <CheckIcon aria-label="The look is done" />}
                        </span>
                      );
                    }
                    const look = step === "runs" ? RUNS : waits;
                    const sign = step === "runs" ? <EyeIcon aria-hidden /> : <HourglassIcon aria-hidden />;
                    const here = totalOf(
                      sums.filter((sum) => sum.rule === rule && sum.package === of.package && sum.waits === stage),
                    );
                    const title = `${of.package}, ${rule}: ${step === "runs" ? "an AI does it now" : "waits"}`;
                    return stage === "look" ? (
                      <span role="img" aria-label={title} title={title} className={`${CELL} ${look}`}>
                        {sign}
                      </span>
                    ) : (
                      <InertiaLink
                        capabilities={capabilities}
                        to="/reports"
                        search={{ repository, package: of.package, rule, waits: stage }}
                        aria-label={`${title}, ${some(here, "report")}`}
                        title={`${title}, ${some(here, "report")}`}
                        className={`${LINK} ${look}`}
                      >
                        {sign}
                      </InertiaLink>
                    );
                  }}
                />
              ))}
            </tbody>
          ))}
        </Grid>
      )}
    </Part>
  );
}
