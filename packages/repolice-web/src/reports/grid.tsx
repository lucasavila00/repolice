// A grid with a column for each package. The name of a package links to its page.
import type { Capabilities } from "@beff/diy";
import { InertiaLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import type { AppInertia } from "../capabilities.ts";
import type { Sum } from "../contract.ts";
import { packageKey } from "./verdict.tsx";

export type Column = Pick<Sum, "package" | "repository">;

/** What each cell has: the same size, with its text or its sign in the middle. */
export const CELL = "flex size-full min-h-7 items-center justify-center rounded-sm tabular-nums";
/** A cell that is a link. */
export const LINK = `${CELL} no-underline hover:outline-2 hover:outline-kumo-brand`;

export function Grid({
  capabilities,
  packages,
  children,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly packages: readonly Column[];
  /** The `tbody` elements. */
  readonly children: ReactNode;
}) {
  return (
    <div className="overflow-x-auto">
      {/* The names of the last columns need a place on the right. */}
      <div className="w-max pr-24">
        <table className="border-separate border-spacing-0.5 text-[12px] leading-4">
          <thead>
            <tr>
              <td className="sticky left-0 bg-kumo-base" />
              {packages.map((of) => (
                <th key={packageKey(of)} scope="col" title={of.package} className="relative h-30 p-0">
                  <InertiaLink
                    capabilities={capabilities}
                    to="/package"
                    search={{ repository: of.repository, package: of.package }}
                    className="absolute bottom-1 left-1/2 w-36 origin-bottom-left -rotate-45 truncate text-left font-normal text-kumo-subtle no-underline hover:underline"
                  >
                    {of.package.split("/").at(-1)}
                  </InertiaLink>
                </th>
              ))}
            </tr>
          </thead>
          {children}
        </table>
      </div>
    </div>
  );
}

export function Row({
  name,
  packages,
  cell,
}: {
  readonly name: ReactNode;
  readonly packages: readonly Column[];
  readonly cell: (of: Column) => ReactNode;
}) {
  return (
    <tr>
      <th scope="row" className="sticky left-0 bg-kumo-base py-1 pr-3 text-left font-normal">
        {name}
      </th>
      {packages.map((of) => (
        <td key={packageKey(of)} className="size-7 min-w-7 p-0">
          {cell(of)}
        </td>
      ))}
    </tr>
  );
}
