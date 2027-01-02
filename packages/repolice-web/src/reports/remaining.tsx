// The remaining work. The looks are counted in checks and the reviews in reports, so each of the two has its own sum. The grid has a
// row for each rule and a column for each package, and each sign and number of it is in one of these sums.
import type { Capabilities } from "@beff/diy";
import { CheckIcon, EyeIcon, HourglassIcon } from "@phosphor-icons/react";
import { InertiaLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import { thousands } from "../board/texts.ts";
import { Tile } from "../board/tile.tsx";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, LookStep, Sum, Waits } from "../contract.ts";
import { Grid, Row } from "./grid.tsx";
import { Group, NOT_ON_A_PHONE, Part, TILE } from "./part.tsx";
import { STEPS, WAITS } from "./verdict.tsx";

/** The colours are the same in the two modes, with their own text. */
const STEP_LOOK: Readonly<Record<Waits, string>> = {
  first: "bg-[#c98500] text-[#0b0b0b]",
  second: "bg-[#2a78d6] text-white",
  decision: "bg-[#d55181] text-white",
};

const LOOKS: Readonly<Record<LookStep, readonly [name: string, look: string, sign: ReactNode]>> = {
  waits: ["Waits for a look", "bg-kumo-tint text-kumo-subtle", <HourglassIcon key="sign" aria-hidden />],
  runs: ["An AI looks at it now", "bg-kumo-contrast text-kumo-inverse", <EyeIcon key="sign" aria-hidden />],
  done: [
    "Nothing is left to do",
    "bg-[#008300]/15 text-kumo-success",
    <CheckIcon key="sign" weight="bold" aria-hidden />,
  ],
};

/** A part of a cell. A cell has more than one when its check waits for more than one thing. */
const PIECE = "flex min-h-4 grow items-center justify-center rounded-sm tabular-nums";

/** A sign of the grid, before the words that say what it is. */
function Key({ look, children }: { readonly look: string; readonly children?: ReactNode | null | undefined }) {
  return (
    <span
      aria-hidden
      className={`inline-flex size-5 shrink-0 items-center justify-center rounded-sm text-[12px] ${look}`}
    >
      {children}
    </span>
  );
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
  /** Each pair of a rule and a package. */
  readonly checks: readonly CheckOf[];
  readonly sums: readonly Sum[];
}) {
  const waiting = sums.filter(({ waits }) => waits != null);
  const reports = (of: readonly Sum[], step: Waits): number =>
    of.filter(({ waits }) => waits === step).reduce((sum, { count }) => sum + count, 0);
  const ofPair = Map.groupBy(waiting, pair);
  const cells = new Map(
    checks.map((check) => [pair(check), { look: check.look, sums: ofPair.get(pair(check)) ?? [] }]),
  );
  const looks = (step: LookStep): number => checks.filter(({ look }) => look === step).length;
  const free = [...cells.values()].filter(({ look, sums: of }) => look === "done" && of.length === 0).length;
  const packages = [...new Set(checks.map((check) => check.package))].map((name) => ({ repository, package: name }));
  const rules = [...new Set(checks.map(({ rule }) => rule))];
  const all = thousands(checks.length);
  return (
    <>
      <div className="grid grid-cols-[2fr_3fr] gap-3 upto640:grid-cols-1">
        <Group title={`Looks: ${thousands(looks("done"))} of ${all} are done`} columns="grid-cols-2">
          {(["waits", "runs"] as const).map((step) => {
            const [name, look, sign] = LOOKS[step];
            return (
              <Tile
                key={step}
                label={
                  <span className="flex items-center gap-2">
                    <Key look={look}>{sign}</Key>
                    {name}
                  </span>
                }
                value={thousands(looks(step))}
              >
                <span className={NOT_ON_A_PHONE}>
                  {step === "waits"
                    ? "A rule and a package that are new, or that changed."
                    : "It searches for problems."}
                </span>
              </Tile>
            );
          })}
        </Group>
        <Group
          title={`Reviews: ${thousands(waiting.reduce((sum, { count }) => sum + count, 0))} reports wait`}
          columns="grid-cols-3"
        >
          {STEPS.map((step) => (
            <InertiaLink
              key={step}
              capabilities={capabilities}
              to="/reports"
              search={{ repository, waits: step }}
              className={TILE}
            >
              <Tile
                label={
                  <span className="flex items-center gap-2">
                    <Key look={STEP_LOOK[step]} />
                    {WAITS[step][0]}
                  </span>
                }
                value={thousands(reports(waiting, step))}
              >
                <span className={NOT_ON_A_PHONE}>{WAITS[step][1]}</span>
              </Tile>
            </InertiaLink>
          ))}
        </Group>
      </div>
      {checks.length > 0 && (
        <Part title="The remaining work">
          <span className="flex flex-wrap items-center gap-2">
            Each cell is one rule and one package. A number is the reports that wait.
            <Key look={LOOKS.done[1]}>{LOOKS.done[2]}</Key>
            Nothing is left to do in {thousands(free)} of the {all}.
          </span>
          <Grid capabilities={capabilities} packages={packages}>
            <tbody>
              {rules.map((rule) => (
                <Row
                  key={rule}
                  name={
                    <span className="whitespace-nowrap upto640:block upto640:max-w-30 upto640:truncate">{rule}</span>
                  }
                  packages={packages}
                  cell={(of) => {
                    const cell = cells.get(pair({ rule, package: of.package }));
                    if (cell == null) {
                      return null;
                    }
                    const steps = STEPS.filter((step) => reports(cell.sums, step) > 0);
                    const where = `${of.package}, ${rule}`;
                    const [name, look, sign] = LOOKS[cell.look];
                    return (
                      <span className="flex min-h-7 flex-col gap-px">
                        {(cell.look !== "done" || steps.length === 0) && (
                          <span
                            role="img"
                            aria-label={`${where}: ${name}`}
                            title={`${where}: ${name}`}
                            className={`${PIECE} ${look}`}
                          >
                            {sign}
                          </span>
                        )}
                        {steps.map((step) => {
                          const count = thousands(reports(cell.sums, step));
                          return (
                            <InertiaLink
                              key={step}
                              capabilities={capabilities}
                              to="/reports"
                              search={{ repository, package: of.package, rule, waits: step }}
                              aria-label={`${where}: ${WAITS[step][0]}, ${count}`}
                              title={`${where}: ${WAITS[step][0]}, ${count}`}
                              className={`${PIECE} no-underline hover:outline-2 hover:outline-kumo-brand ${STEP_LOOK[step]}`}
                            >
                              {count}
                            </InertiaLink>
                          );
                        })}
                      </span>
                    );
                  }}
                />
              ))}
            </tbody>
          </Grid>
        </Part>
      )}
    </>
  );
}
