// JSON as a tree that opens and closes, and as text to copy. It knows nothing of what the names mean.
import { Button, LayerCard } from "@cloudflare/kumo";
import { useState } from "react";

/** A list or an object with more items than this starts closed, but not the first one. */
const OPEN = 20;

function Leaf({ value }: { readonly value: unknown }) {
  if (typeof value !== "string") return <span className="text-kumo-link">{JSON.stringify(value)}</span>;
  // Only these: a link such as `javascript:` runs code.
  if (/^https?:\/\//.test(value)) {
    return (
      <a href={value} rel="noopener noreferrer" target="_blank" className="text-kumo-link underline">
        {value}
      </a>
    );
  }
  return <span className="whitespace-pre-wrap text-kumo-success">{value}</span>;
}

function Node({
  name,
  value,
  isFirst,
}: {
  readonly name?: string | null | undefined;
  readonly value: unknown;
  readonly isFirst?: true | null | undefined;
}) {
  const label = name != null && <span className="text-kumo-subtle">{name}: </span>;
  const items = typeof value === "object" && value != null ? Object.entries(value) : null;
  const [open, close] = Array.isArray(value) ? ["[", "]"] : ["{", "}"];
  if (items == null || items.length === 0) {
    return (
      <div className="pl-4">
        {label}
        {items == null ? <Leaf value={value} /> : open + close}
      </div>
    );
  }
  return (
    <details open={isFirst === true || items.length <= OPEN}>
      <summary className="cursor-pointer">
        {label}
        {open}{" "}
        <span className="text-kumo-subtle">
          {items.length} {items.length === 1 ? "item" : "items"}
        </span>{" "}
        {close}
      </summary>
      <div className="ml-1 border-l border-kumo-line pl-3">
        {items.map(([key, item]) => (
          <Node key={key} name={key} value={item} />
        ))}
      </div>
    </details>
  );
}

export function JsonTree({ value }: { readonly value: unknown }) {
  const [asText, setAsText] = useState(false);
  return (
    <LayerCard className="relative p-4 pr-28 font-code text-[13px] leading-6 wrap-anywhere">
      <Button
        variant="secondary"
        size="sm"
        className="absolute top-3 right-3 font-app"
        onClick={() => setAsText(!asText)}
      >
        {asText ? "As a tree" : "As text"}
      </Button>
      {asText ? (
        <pre className="m-0 whitespace-pre-wrap select-all">{JSON.stringify(value, null, 2)}</pre>
      ) : (
        <Node value={value} isFirst />
      )}
    </LayerCard>
  );
}
