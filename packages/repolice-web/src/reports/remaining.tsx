// The remaining work: a row for each rule, a column for each package. A cell has the first thing that its check waits for.
import type { Capabilities } from "@beff/diy";
import { CheckIcon, EyeIcon, HourglassIcon } from "@phosphor-icons/react";
import { InertiaLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import { thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, Sum, Waits } from "../contract.ts";
import { CELL, Grid, LINK, Row } from "./grid.tsx";
import { STEPS, WAITS } from "./verdict.tsx";

type State = Waits | "done" | "look" | "runs";

/** The order is that of the work. The colours of the steps are the same in the two modes, with their own text. */
const STATES: Readonly<Record<State, readonly [name: string, look: string, sign: ReactNode]>> = {
  look: ["Waits for a look", "bg-kumo-tint text-kumo-subtle", <HourglassIcon key="sign" aria-hidden />],
  runs: ["An AI looks at it now", "bg-kumo-contrast text-kumo-inverse", <EyeIcon key="sign" aria-hidden />],
  first: [WAITS.first[0], "bg-[#c98500] text-[#0b0b0b]", "3"],
  second: [WAITS.second[0], "bg-[#2a78d6] text-white", "3"],
  decision: [WAITS.decision[0], "bg-[#d55181] text-white", "3"],
  done: ["Done", "bg-[#008300]/15 text-kumo-success", <CheckIcon key="sign" weight="bold" aria-hidden />],
};
const ORDER: readonly State[] = ["look", "runs", ...STEPS, "done"];

interface Cell {
  readonly state: State;
  /** How many reports wait for this step. */
  readonly count: number;
}

function cellOf({ look }: CheckOf, sums: readonly Sum[]): Cell {
  if (look !== "done") {
    return { state: look === "runs" ? "runs" : "look", count: 0 };
  }
  for (const step of STEPS) {
    const count = sums.filter(({ waits }) => waits === step).reduce((sum, of) => sum + of.count, 0);
    if (count > 0) {
      return { state: step, count };
    }
  }
  return { state: "done", count: 0 };
}

const pair = ({ package: name, rule }: Pick<Sum, "package" | "rule">): string => `${rule} ${name}`;

export function Remaining({
  capabilities,
  repository,
  checks,
  sums,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly repository: string;
  readonly checks: readonly CheckOf[];
  readonly sums: readonly Sum[];
}) {
  const waiting = Map.groupBy(
    sums.filter(({ waits }) => waits != null),
    pair,
  );
  const cells = new Map(checks.map((check) => [pair(check), cellOf(check, waiting.get(pair(check)) ?? [])]));
  const packages = [...new Set(checks.map((check) => check.package))].map((name) => ({ repository, package: name }));
  const rules = [...new Set(checks.map(({ rule }) => rule))];
  const done = [...cells.values()].filter(({ state }) => state === "done").length;
  return (
    <>
      <span>
        {thousands(done)} of {thousands(cells.size)} checks are done. A check is one rule and one package.
      </span>
      <div className="flex flex-wrap gap-x-5 gap-y-2 text-[13px]">
        {ORDER.map((state) => {
          const [name, look, sign] = STATES[state];
          return (
            <span key={state} className="flex items-center gap-2">
              <span aria-hidden className={`flex size-5 items-center justify-center rounded-sm text-[11px] ${look}`}>
                {sign}
              </span>
              {name}
            </span>
          );
        })}
      </div>
      <Grid capabilities={capabilities} packages={packages}>
        <tbody>
          {rules.map((rule) => (
            <Row
              key={rule}
              name={<span className="whitespace-nowrap upto640:block upto640:max-w-30 upto640:truncate">{rule}</span>}
              packages={packages}
              cell={(of) => {
                const cell = cells.get(pair({ rule, package: of.package }));
                if (cell == null) {
                  return null;
                }
                const { state, count } = cell;
                const [name, look, sign] = STATES[state];
                const title = `${of.package}, ${rule}: ${name}${count > 0 ? ` (${thousands(count)})` : ""}`;
                // A look has no report yet.
                return state === "look" || state === "runs" ? (
                  <span role="img" aria-label={title} title={title} className={`${CELL} ${look}`}>
                    {sign}
                  </span>
                ) : (
                  <InertiaLink
                    capabilities={capabilities}
                    to="/reports"
                    search={{ repository, package: of.package, rule, ...(state === "done" ? {} : { waits: state }) }}
                    aria-label={title}
                    title={title}
                    className={`${LINK} ${look}`}
                  >
                    {state === "done" ? sign : count}
                  </InertiaLink>
                );
              }}
            />
          ))}
        </tbody>
      </Grid>
    </>
  );
}
