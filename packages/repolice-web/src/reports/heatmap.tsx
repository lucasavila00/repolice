// Where the open reports are: a row for each sentence of a rule, a column for each package. Each
// cell and each package links to its reports.
import type { Capabilities } from "@beff/diy";
import { ChartPalette } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";

import type { AppInertia } from "../capabilities.ts";
import { CodeText } from "../code-text.tsx";
import type { Sum } from "../contract.ts";
import { CELL, Grid, LINK, Row } from "./grid.tsx";
import { counts, groups, open, packageKey, sentenceKey } from "./verdict.tsx";

/** The colour of a cell and of its number. More reports are further from the colour of the page, in the two modes. */
function shade(
  count: number,
  most: number,
  isDark: boolean,
): { readonly backgroundColor: string; readonly color: string } {
  const steps = ChartPalette.sequential("blues", isDark);
  const step = Math.min(steps.length - 1, Math.floor(((count - 1) * steps.length) / most));
  const isLightCell = isDark ? step >= 2 : step <= 2;
  return { backgroundColor: steps[step] ?? "", color: isLightCell ? "#0b0b0b" : "#ffffff" };
}

const openOf = (sums: readonly Sum[]): number => open(counts(sums));
const byOpen = (a: readonly Sum[], b: readonly Sum[]): number => openOf(b) - openOf(a);

export function Heatmap({
  capabilities,
  sums,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly sums: readonly Sum[];
  readonly isDark: boolean;
}) {
  const opens = sums.filter(({ verdict }) => verdict === "right" || verdict === "initial");
  const packages = groups(opens, packageKey)
    .toSorted(byOpen)
    .flatMap((group) => group.slice(0, 1));
  const rules = groups(opens, ({ rule }) => rule)
    .toSorted(byOpen)
    .map((group) => ({
      rule: group[0]?.rule ?? "",
      sentences: groups(group, sentenceKey).toSorted(byOpen),
    }));
  const cells = new Map(
    groups(opens, (sum) => `${sentenceKey(sum)} ${packageKey(sum)}`).map((group) => [
      group.map((sum) => `${sentenceKey(sum)} ${packageKey(sum)}`)[0],
      openOf(group),
    ]),
  );
  const most = Math.max(1, ...cells.values());
  return (
    <Grid capabilities={capabilities} packages={packages}>
      {rules.map(({ rule, sentences }) => (
        <tbody key={rule}>
          <tr>
            <th scope="rowgroup" className="sticky left-0 bg-kumo-base pt-2 pb-1 text-left font-semibold">
              {rule}
            </th>
          </tr>
          {sentences.map(([of]) =>
            of == null ? null : (
              <Row
                key={sentenceKey(of)}
                name={
                  <span className="line-clamp-2 w-77 min-w-57 upto640:w-37 upto640:min-w-37" title={of.sentence}>
                    <CodeText text={of.sentence} />
                  </span>
                }
                packages={packages}
                cell={(column) => {
                  const count = cells.get(`${sentenceKey(of)} ${packageKey(column)}`) ?? 0;
                  return count === 0 ? (
                    <span className={`${CELL} bg-kumo-tint`} />
                  ) : (
                    <InertiaLink
                      capabilities={capabilities}
                      to="/reports"
                      search={{
                        repository: column.repository,
                        package: column.package,
                        rule: of.rule,
                        sentence: of.sentence,
                      }}
                      title={`${String(count)} open in ${column.package}: ${of.sentence}`}
                      className={LINK}
                      style={shade(count, most, isDark)}
                    >
                      {count}
                    </InertiaLink>
                  );
                }}
              />
            ),
          )}
        </tbody>
      ))}
    </Grid>
  );
}
