// The work as a pipeline: a look gives reports, two reviews check them, and a decision ends what the reviews do not agree on. Each
// stage has one counter, and one part of the grid. Each number counts checks, which are the cells: never the reports in them.
import type { Capabilities } from "@beff/diy";
import { Button } from "@cloudflare/kumo";
import { ArrowRightIcon, CheckIcon, EyeIcon, HourglassIcon, QuestionIcon, WrenchIcon } from "@phosphor-icons/react";
import { InertiaLink } from "aula-inertia/react";
import { Fragment, type ReactNode, useState } from "react";

import { thousands } from "../board/texts.ts";
import { Tile } from "../board/tile.tsx";
import type { AppInertia } from "../capabilities.ts";
import type { CheckOf, Sum } from "../contract.ts";
import { CELL, Grid, LINK, Row } from "./grid.tsx";
import { Heatmap } from "./heatmap.tsx";
import { NOT_ON_A_PHONE, Part, TILE } from "./part.tsx";

type Stage = "decision" | "first" | "look" | "second";

/** The colours are the same in the two modes, with their own text. */
const STAGES: readonly (readonly [stage: Stage, name: string, text: string, waits: string])[] = [
  ["look", "1. Look", "An AI searches for problems.", "bg-kumo-contrast/15"],
  ["first", "2. First review", "A model says if each report is right.", "bg-[#c98500] text-[#0b0b0b]"],
  ["second", "3. Second review", "Another model says it too.", "bg-[#2a78d6] text-white"],
  ["decision", "4. Decision", "The reviews do not agree. A stronger model decides.", "bg-[#d55181] text-white"],
];

/** The work after repolice: the team of the repository does it, in its own way. */
const WORK = "bg-[#008300] text-white";
/** All its reports are outdated. */
const MAYBE = "border border-dashed border-[#008300] text-kumo-success";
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

/** The name of a part of the grid, and how many checks are in it. */
function Head({ name, count }: { readonly name: string; readonly count: number }) {
  return (
    <tr>
      <th
        scope="rowgroup"
        className="sticky left-0 bg-kumo-base pt-3 pr-3 pb-1 text-left font-semibold whitespace-nowrap"
      >
        <span className="flex justify-between gap-3">
          <span>{name}</span>
          <span className="tabular-nums">{thousands(count)}</span>
        </span>
      </th>
    </tr>
  );
}

/** The name of a rule, and how many of the checks are of it. */
function Name({ rule, checks }: { readonly rule: string; readonly checks: readonly CheckOf[] }) {
  return (
    <span className="flex justify-between gap-3">
      <span className="whitespace-nowrap upto640:max-w-28 upto640:truncate">{rule}</span>
      <span className="tabular-nums">{thousands(checks.filter((check) => check.rule === rule).length)}</span>
    </span>
  );
}

export function Remaining({
  capabilities,
  repository,
  checks,
  sums,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly repository: string;
  /** Each pair of a rule and a package. */
  readonly checks: readonly CheckOf[];
  readonly sums: readonly Sum[];
  readonly isDark: boolean;
}) {
  const [hasDetails, setHasDetails] = useState(false);
  const packages = [...new Set(checks.map((check) => check.package))].map((name) => ({ repository, package: name }));
  const rules = [...new Set(checks.map(({ rule }) => rule))];
  const right = sums.filter(({ verdict }) => verdict === "right");
  const toCorrect = checks.filter(({ rule, package: name }) =>
    right.some((sum) => sum.rule === rule && sum.package === name),
  );
  const workName = `5. Work for ${repository.split("/").at(-1) ?? repository}`;
  const arrow = <ArrowRightIcon aria-hidden className="shrink-0 self-center text-kumo-subtle upto640:hidden" />;
  const left = (stage: Stage): readonly CheckOf[] => checks.filter((check) => check[stage] !== "done");
  return (
    <Part title="The remaining work">
      <span>
        Each number is a count of checks. A check is one rule and one package: there are {thousands(checks.length)}. It
        can be in more than one part, because a package can change while its reports wait.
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
          <Tile label={workName} value={thousands(toCorrect.length)}>
            <span className={NOT_ON_A_PHONE}>
              The reports are right. You choose how to correct them. {some(totalOf(right), "report")}, and{" "}
              {thousands(totalOf(right.filter(({ outdated }) => outdated)))} of them are maybe corrected.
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
        <Key look={WORK} sign={<WrenchIcon />}>
          Something to correct
        </Key>
        <Key look={MAYBE} sign={<QuestionIcon />}>
          Maybe corrected: the code changed, and no look read it
        </Key>
      </div>
      {checks.length > 0 && (
        <Grid capabilities={capabilities} packages={packages}>
          {STAGES.map(([stage, name, , waits]) => (
            <tbody key={stage}>
              <Head name={name} count={left(stage).length} />
              {/* A stage with nothing left is only its name and its 0. */}
              {(left(stage).length === 0 ? [] : rules).map((rule) => (
                <Row
                  key={rule}
                  name={<Name rule={rule} checks={left(stage)} />}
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
          <tbody>
            <Head name={workName} count={toCorrect.length} />
            {(toCorrect.length === 0 ? [] : rules).map((rule) => (
              <Row
                key={rule}
                name={<Name rule={rule} checks={toCorrect} />}
                packages={packages}
                cell={(of) => {
                  const here = right.filter((sum) => sum.rule === rule && sum.package === of.package);
                  if (here.length === 0) {
                    return <span className={`${CELL} bg-kumo-tint`} />;
                  }
                  const maybe = totalOf(here.filter(({ outdated }) => outdated));
                  const title = `${of.package}, ${rule}: ${some(totalOf(here), "report")} to correct${maybe === 0 ? "" : `, ${thousands(maybe)} maybe corrected`}`;
                  const isMaybe = maybe === totalOf(here);
                  return (
                    <InertiaLink
                      capabilities={capabilities}
                      to="/reports"
                      search={{ repository, package: of.package, rule, verdict: "right" }}
                      aria-label={title}
                      title={title}
                      className={`${LINK} ${isMaybe ? MAYBE : WORK}`}
                    >
                      {isMaybe ? <QuestionIcon aria-hidden /> : <WrenchIcon aria-hidden />}
                    </InertiaLink>
                  );
                }}
              />
            ))}
          </tbody>
        </Grid>
      )}
      {right.length > 0 && (
        <>
          <Button
            variant="secondary"
            size="sm"
            className="self-start"
            aria-expanded={hasDetails}
            onClick={() => {
              setHasDetails(!hasDetails);
            }}
          >
            {hasDetails ? "Hide the details" : `Show the details of the ${some(totalOf(right), "report")} to correct`}
          </Button>
          {hasDetails && (
            <>
              <span>Each row is one sentence of a rule. Here a number is a count of reports.</span>
              <Heatmap capabilities={capabilities} sums={right} isDark={isDark} />
            </>
          )}
        </>
      )}
    </Part>
  );
}
