// A text of an AI. What is between two backticks is code.
import type { ReactNode } from "react";

export function CodeText({ text }: { readonly text: string }): ReactNode {
  const parts = text.split("`");
  // With an odd number of backticks nobody knows which one is a start.
  if (parts.length % 2 === 0) return text;
  return parts.map((part, index) =>
    index % 2 === 0 ? (
      part
    ) : (
      <code key={`${String(index)} ${part}`} className="rounded-sm bg-kumo-tint px-1 font-code text-[0.92em]">
        {part}
      </code>
    ),
  );
}
