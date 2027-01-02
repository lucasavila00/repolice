// The parts of the overview: a card with a title, and a title with a row of numbers.
import { LayerCard, Text } from "@cloudflare/kumo";
import type { ReactNode } from "react";

/** The link around a number. */
export const TILE = "rounded-xl text-kumo-default no-underline hover:outline-2 hover:outline-kumo-brand";

/** A phone has no place for the long texts: all the numbers must be there with no scroll. */
export const NOT_ON_A_PHONE = "upto640:hidden";

export function Part({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <LayerCard className="flex min-w-0 flex-col gap-4 p-4">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      {children}
    </LayerCard>
  );
}

/** Numbers in one row. */
export function Group({
  title,
  columns,
  children,
}: {
  readonly title: string;
  /** The classes that say how many columns it has. */
  readonly columns: string;
  readonly children: ReactNode;
}) {
  return (
    <section className="flex flex-col gap-2">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      <div className={`grid grow gap-3 upto640:gap-2 ${columns}`}>{children}</div>
    </section>
  );
}
