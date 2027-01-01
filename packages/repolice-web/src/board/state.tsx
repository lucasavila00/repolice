import { Badge } from "@cloudflare/kumo";

import type { State } from "../contract.ts";

/** Each state, in the order of the page. */
export const STATES: Readonly<
  Record<State, { readonly word: string; readonly look: "info" | "neutral" | "warning" | "success" | "error" }>
> = {
  active: { word: "Active", look: "info" },
  waiting: { word: "Waiting", look: "neutral" },
  paused: { word: "Paused", look: "warning" },
  completed: { word: "Completed", look: "success" },
  failed: { word: "Failed", look: "error" },
};

export function StateBadge({ state }: { readonly state: State }) {
  const { word, look } = STATES[state];
  if (look === "info") return <Badge variant="info">{word}</Badge>;
  return (
    <Badge variant={look} appearance="dot">
      {word}
    </Badge>
  );
}
