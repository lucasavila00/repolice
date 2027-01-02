import { LayerCard } from "@cloudflare/kumo";
import type { ReactNode } from "react";

/** One number, its name and what it means. */
export function Tile({
  label,
  value,
  isUrgent,
  children,
}: {
  readonly label: ReactNode;
  readonly value: string;
  /** If a person must see it first. */
  readonly isUrgent?: boolean | null | undefined;
  readonly children: ReactNode;
}) {
  return (
    <LayerCard className="flex h-full flex-col gap-1 p-4">
      <span className="text-kumo-subtle">{label}</span>
      <strong
        className={`leading-8 font-semibold tabular-nums ${isUrgent === true ? "text-[34px] text-kumo-danger" : "text-[24px]"}`}
      >
        {value}
      </strong>
      <span className="text-[13px] text-kumo-subtle">{children}</span>
    </LayerCard>
  );
}
