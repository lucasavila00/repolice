// The sums of each rule or package as bars, with one part for each verdict. Each bar links to its reports.
import type { Capabilities } from "@beff/diy";
import { ChartLegend } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";

import { thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import { CodeText } from "../code-text.tsx";
import type { Find, Sum } from "../contract.ts";
import { type Counts, VERDICTS, color, counts, rightPercent, total, word } from "./verdict.tsx";

export interface Line {
  readonly key: string;
  readonly name: string;
  readonly below?: string | null | undefined;
  readonly find: Find;
  readonly sums: readonly Sum[];
}

export function Legend({ of, isDark }: { readonly of: Counts; readonly isDark: boolean }) {
  return (
    <div className="flex flex-wrap gap-x-5 gap-y-2">
      {VERDICTS.map((verdict) => (
        <ChartLegend.SmallItem
          key={verdict}
          name={word(verdict)}
          color={color(verdict, isDark)}
          value={thousands(of[verdict])}
        />
      ))}
    </div>
  );
}

/** One bar, with a part for each verdict. */
export function Bar({ of, most, isDark }: { readonly of: Counts; readonly most: number; readonly isDark: boolean }) {
  const text = VERDICTS.filter((verdict) => of[verdict] > 0).map(
    (verdict) => `${word(verdict)}: ${String(of[verdict])}`,
  );
  return (
    <span role="img" aria-label={text.join(", ")} title={text.join(", ")} className="flex h-3 gap-0.5">
      {VERDICTS.map((verdict) =>
        of[verdict] === 0 ? null : (
          <span
            key={verdict}
            className="h-full rounded-xs"
            style={{ width: `${String((of[verdict] * 100) / most)}%`, backgroundColor: color(verdict, isDark) }}
          />
        ),
      )}
    </span>
  );
}

export function Breakdown({
  capabilities,
  lines,
  isDark,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly lines: readonly Line[];
  readonly isDark: boolean;
}) {
  const rows = lines.map((line) => ({ ...line, of: counts(line.sums) })).toSorted((a, b) => total(b.of) - total(a.of));
  const most = Math.max(1, ...rows.map(({ of }) => total(of)));
  return (
    <div className="max-h-[440px] overflow-y-auto">
      <table className="w-full table-fixed border-collapse text-[13px] leading-5">
        <thead className="sticky top-0 bg-kumo-base text-left text-kumo-subtle">
          <tr>
            <th className="w-1/2 pb-2 font-normal">Name</th>
            <th className="pb-2 font-normal">Reports</th>
            <th className="w-10 pb-2 text-right font-normal">All</th>
            <th className="w-14 pb-2 text-right font-normal" title="Of the reviewed reports">
              Right
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map(({ key, name, below, find, of }) => {
            const percent = rightPercent(of);
            return (
              <tr key={key} className="border-t border-kumo-line align-top">
                <td className="py-1.5 pr-3">
                  <InertiaLink
                    capabilities={capabilities}
                    to="/reports"
                    search={find}
                    title={name}
                    className="line-clamp-2 wrap-anywhere text-kumo-default hover:underline"
                  >
                    <CodeText text={name} />
                  </InertiaLink>
                  {below != null && <span className="text-[12px] text-kumo-subtle">{below}</span>}
                </td>
                <td className="py-3">
                  <Bar of={of} most={most} isDark={isDark} />
                </td>
                <td className="py-1.5 text-right tabular-nums">{thousands(total(of))}</td>
                <td className="py-1.5 text-right tabular-nums">{percent == null ? "–" : `${String(percent)}%`}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
