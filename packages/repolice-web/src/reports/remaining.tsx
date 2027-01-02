// The remaining work: a row for each rule, a column for each package. A cell has the first thing that its check waits for.
import type { Capabilities } from "@beff/diy";
import { CheckIcon, EyeIcon, HourglassIcon } from "@phosphor-icons/react";
import { InertiaLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import { thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, LookStep, Sum, Waits } from "../contract.ts";
import { CELL, Grid, LINK, Row } from "./grid.tsx";
import { STEPS, WAITS } from "./verdict.tsx";

/** What one sign of a cell says. */
type Sign = Waits | "done" | "look" | "runs";

/** In the order of the work. The colours of the steps are the same in the two modes, with their own text. */
const SIGNS: Readonly<Record<Sign, readonly [name: string, look: string, sign: ReactNode]>> = {
  look: ["Waits for a look", "bg-kumo-tint text-kumo-subtle", <HourglassIcon key="sign" aria-hidden />],
  runs: ["An AI looks at it now", "bg-kumo-contrast text-kumo-inverse", <EyeIcon key="sign" aria-hidden />],
  first: [WAITS.first[0], "bg-[#c98500] text-[#0b0b0b]", "3"],
  second: [WAITS.second[0], "bg-[#2a78d6] text-white", "3"],
  decision: [WAITS.decision[0], "bg-[#d55181] text-white", "3"],
  done: ["Done", "bg-[#008300]/15 text-kumo-success", <CheckIcon key="sign" weight="bold" aria-hidden />],
};
const ORDER: readonly Sign[] = ["look", "runs", ...STEPS, "done"];

/** The look and the reports wait apart from each other: a package can change while its reports wait for a review. */
interface Cell {
  readonly look: "look" | "runs" | null | undefined;
  /** The steps that have reports, and how many, in the order of the work. */
  readonly steps: readonly (readonly [step: Waits, count: number])[];
}

const LOOKS: Readonly<Record<LookStep, Cell["look"]>> = { waits: "look", runs: "runs", done: null };

function cellOf({ look }: CheckOf, sums: readonly Sum[]): Cell {
  const steps = STEPS.map(
    (step) => [step, sums.filter(({ waits }) => waits === step).reduce((sum, of) => sum + of.count, 0)] as const,
  );
  return { look: LOOKS[look], steps: steps.filter(([, count]) => count > 0) };
}

const isDone = ({ look, steps }: Cell): boolean => look == null && steps.length === 0;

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
  const done = [...cells.values()].filter(isDone).length;
  return (
    <>
      <span>
        {thousands(done)} of {thousands(cells.size)} checks are done. A check is one rule and one package. A number with
        a sign next to it: its reports wait, and it waits for a look too.
      </span>
      <div className="flex flex-wrap gap-x-5 gap-y-2 text-[13px]">
        {ORDER.map((of) => {
          const [name, look, sign] = SIGNS[of];
          return (
            <span key={of} className="flex items-center gap-2">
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
                const { look, steps } = cell;
                const [first] = steps;
                const texts = [
                  ...(look == null ? [] : [SIGNS[look][0]]),
                  ...steps.map(([step, count]) => `${SIGNS[step][0]}: ${thousands(count)}`),
                ];
                const title = `${of.package}, ${rule}. ${texts.join(". ") || SIGNS.done[0]}`;
                // A look has no report yet.
                if (look != null && first == null) {
                  return (
                    <span role="img" aria-label={title} title={title} className={`${CELL} ${SIGNS[look][1]}`}>
                      {SIGNS[look][2]}
                    </span>
                  );
                }
                return (
                  <InertiaLink
                    capabilities={capabilities}
                    to="/reports"
                    search={{ repository, package: of.package, rule }}
                    aria-label={title}
                    title={title}
                    className={`${LINK} ${SIGNS[first?.[0] ?? "done"][1]}`}
                  >
                    {first == null ? SIGNS.done[2] : thousands(steps.reduce((sum, [, count]) => sum + count, 0))}
                    {look != null && <span className="text-[10px]">{SIGNS[look][2]}</span>}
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
