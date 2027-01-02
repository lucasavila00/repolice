// The work as a pipeline: a look gives reports, two reviews check them, and a decision ends what the reviews do not agree on. Each
// stage has one counter, and one part of the grid that adds up to it.
import type { Capabilities } from "@beff/diy";
import { ArrowRightIcon, CheckIcon, EyeIcon, HourglassIcon } from "@phosphor-icons/react";
import { InertiaLink } from "aula-inertia/react";
import { Fragment, type ReactNode } from "react";

import { thousands } from "../board/texts.ts";
import { Tile } from "../board/tile.tsx";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, LookStep, Sum, Waits } from "../contract.ts";
import { CELL, Grid, LINK, Row } from "./grid.tsx";
import { NOT_ON_A_PHONE, Part, TILE } from "./part.tsx";
import { STEPS } from "./verdict.tsx";

/** The stages after the look. The colours are the same in the two modes, with their own text. */
const STAGES: Readonly<Record<Waits, readonly [name: string, text: string, look: string]>> = {
  first: ["2. First review", "A model says if the report is right.", "bg-[#c98500] text-[#0b0b0b]"],
  second: ["3. Second review", "Another model says it too.", "bg-[#2a78d6] text-white"],
  decision: ["4. Decision", "The two reviews do not agree. A stronger model decides.", "bg-[#d55181] text-white"],
};

const LOOKS: Readonly<Record<LookStep, readonly [name: string, look: string, sign: ReactNode]>> = {
  waits: ["waits", "bg-kumo-contrast/15", <HourglassIcon key="sign" aria-hidden />],
  runs: ["an AI does it now", "bg-kumo-contrast text-kumo-inverse", <EyeIcon key="sign" aria-hidden />],
  done: ["done", "bg-kumo-tint text-kumo-success", <CheckIcon key="sign" aria-hidden />],
};

const totalOf = (sums: readonly Sum[]): number => sums.reduce((sum, { count }) => sum + count, 0);
const some = (count: number, unit: string): string => `${thousands(count)} ${unit}${count === 1 ? "" : "s"}`;

/** The name of a rule, and how much of it is left in this stage. */
function Name({ rule, count }: { readonly rule: string; readonly count: number }) {
  return (
    <span className="flex justify-between gap-3">
      <span className="whitespace-nowrap upto640:max-w-28 upto640:truncate">{rule}</span>
      <strong className="tabular-nums">{thousands(count)}</strong>
    </span>
  );
}

/** A part of the grid: its name, its counter, and a row for each rule. */
function Stage({
  name,
  left,
  children,
}: {
  readonly name: string;
  readonly left: string;
  readonly children: ReactNode;
}) {
  return (
    <tbody>
      <tr>
        <th scope="rowgroup" className="sticky left-0 bg-kumo-base pt-3 pb-1 text-left font-semibold whitespace-nowrap">
          {name}: {left}
        </th>
      </tr>
      {children}
    </tbody>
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
  const open = checks.filter(({ look }) => look !== "done");
  const runs = open.filter(({ look }) => look === "runs").length;
  const checked = totalOf(sums.filter(({ verdict }) => verdict === "right"));
  const stages = STEPS.map((step) => ({ step, waiting: sums.filter(({ waits }) => waits === step) }));
  const arrow = <ArrowRightIcon aria-hidden className="shrink-0 self-center text-kumo-subtle upto640:hidden" />;
  return (
    <Part title="The remaining work">
      <div className="flex gap-2 upto640:grid upto640:grid-cols-2">
        <div className="min-w-0 flex-1">
          <Tile label="1. Look" value={some(open.length, "check")}>
            <span className={NOT_ON_A_PHONE}>
              An AI searches one package for one rule. {thousands(checks.length - open.length)} of{" "}
              {thousands(checks.length)} are done.
            </span>
          </Tile>
        </div>
        {stages.map(({ step, waiting }) => (
          <Fragment key={step}>
            {arrow}
            <InertiaLink
              capabilities={capabilities}
              to="/reports"
              search={{ repository, waits: step }}
              className={`min-w-0 flex-1 ${TILE}`}
            >
              <Tile label={STAGES[step][0]} value={some(totalOf(waiting), "report")}>
                <span className={NOT_ON_A_PHONE}>{STAGES[step][1]}</span>
              </Tile>
            </InertiaLink>
          </Fragment>
        ))}
        {arrow}
        <InertiaLink
          capabilities={capabilities}
          to="/reports"
          search={{ repository, verdict: "right" }}
          className={`min-w-0 flex-1 ${TILE}`}
        >
          <Tile label="Checked" value={some(checked, "report")}>
            <span className={NOT_ON_A_PHONE}>
              They are right. After a correction, a new look and its reviews close them.
            </span>
          </Tile>
        </InertiaLink>
      </div>
      {checks.length > 0 && (
        <Grid capabilities={capabilities} packages={packages}>
          <Stage name="1. Look" left={`${some(open.length, "check")} left, ${thousands(runs)} of them now`}>
            {rules.map((rule) => (
              <Row
                key={rule}
                name={<Name rule={rule} count={open.filter((check) => check.rule === rule).length} />}
                packages={packages}
                cell={(of) => {
                  const check = checks.find((one) => one.rule === rule && one.package === of.package);
                  if (check == null) {
                    return null;
                  }
                  const [name, look, sign] = LOOKS[check.look];
                  const title = `${of.package}, ${rule}: the look ${check.look === "waits" ? name : `is ${name}`}`;
                  return (
                    <span role="img" aria-label={title} title={title} className={`${CELL} ${look}`}>
                      {sign}
                    </span>
                  );
                }}
              />
            ))}
          </Stage>
          {stages.map(({ step, waiting }) => (
            <Stage key={step} name={STAGES[step][0]} left={`${some(totalOf(waiting), "report")} left`}>
              {rules
                .map((rule) => ({ rule, here: waiting.filter((sum) => sum.rule === rule) }))
                .filter(({ here }) => here.length > 0)
                .map(({ rule, here }) => (
                  <Row
                    key={rule}
                    name={<Name rule={rule} count={totalOf(here)} />}
                    packages={packages}
                    cell={(of) => {
                      const count = totalOf(here.filter((sum) => sum.package === of.package));
                      return count === 0 ? (
                        <span className={`${CELL} bg-kumo-tint`} />
                      ) : (
                        <InertiaLink
                          capabilities={capabilities}
                          to="/reports"
                          search={{ repository, package: of.package, rule, waits: step }}
                          title={`${of.package}, ${rule}: ${some(count, "report")}`}
                          className={`${LINK} ${STAGES[step][2]}`}
                        >
                          {count}
                        </InertiaLink>
                      );
                    }}
                  />
                ))}
            </Stage>
          ))}
        </Grid>
      )}
    </Part>
  );
}
