// Makes a prompt for an AI: the work, the values of its places, and the text to copy. A place with no value is orange, and then
// the text cannot be copied.
import type { Capabilities } from "@beff/diy";
import { Button, Input, InputArea, LayerCard, Tabs } from "@cloudflare/kumo";
import { CheckIcon, CopyIcon } from "@phosphor-icons/react";
import { useState } from "react";

import type { ClipboardCapability } from "../capabilities.ts";
import { FIELDS, PROMPTS, type Values, WORKS, type Work, problem, promptText, uses } from "./prompt.ts";

const LABELS: Readonly<
  Record<keyof Values, { readonly label: string; readonly example: string; readonly about: string }>
> = {
  repository: { label: "Repository", example: "owner/name", about: "On GitHub" },
  folder: { label: "Folder", example: "~/code/name", about: "Your checkout, on the computer of the AI" },
  most: { label: "Subagents at the same time", example: "3", about: "Three is a good start" },
};

export function PromptBuilder({
  capabilities,
  repositories,
}: {
  readonly capabilities: Capabilities<ClipboardCapability>;
  /** Those that the queue knows. */
  readonly repositories: readonly string[];
}) {
  const [work, setWork] = useState<Work>("suspect");
  const [values, setValues] = useState<Values>({ repository: repositories[0] ?? "", folder: "", most: "3" });
  const [more, setMore] = useState("");
  const [copied, setCopied] = useState<string | null | undefined>(null);
  const fields = FIELDS.filter((field) => uses(work, field));
  const missing = fields.filter((field) => problem(field, values[field]) != null);
  const text = missing.length === 0 ? promptText(work, values, more) : null;
  const isCopied = text != null && copied === text;
  return (
    <div className="flex flex-col gap-3">
      <Tabs
        variant="segmented"
        aria-label="The work"
        className="max-w-full overflow-x-auto"
        value={work}
        onValueChange={(next) => setWork(WORKS.find((one) => one.work === next)?.work ?? work)}
        tabs={WORKS.map((one) => ({ value: one.work, label: one.name }))}
      />
      <span className="text-kumo-subtle">{WORKS.find((one) => one.work === work)?.about}</span>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(20rem,100%),1fr))] items-start gap-4">
        <div className="flex flex-col gap-4">
          {fields.map((field) => {
            const { label, example, about } = LABELS[field];
            const wrong = problem(field, values[field]);
            return (
              <Input
                key={field}
                label={label}
                // An empty field is not an error before the person wrote in it: the prompt shows that it is missing.
                {...(wrong == null || values[field] === "" ? { description: about } : { error: wrong })}
                placeholder={example}
                value={values[field]}
                inputMode={field === "most" ? "numeric" : "text"}
                autoComplete="off"
                spellCheck={false}
                className="w-full"
                onChange={(event) => setValues({ ...values, [field]: event.target.value })}
              />
            );
          })}
          <InputArea
            label="Your own words"
            description="They go to the end of the prompt"
            placeholder="For example: only the packages in crates/"
            value={more}
            rows={3}
            className="w-full"
            onChange={(event) => setMore(event.target.value)}
          />
        </div>
        <LayerCard className="flex flex-col">
          <div aria-live="polite" className="p-4 leading-6 wrap-anywhere whitespace-pre-wrap">
            {PROMPTS[work].map((part, index) => {
              if (typeof part === "string") return part;
              const isMissing = problem(part.field, values[part.field]) != null;
              return (
                <mark
                  key={`${part.field} ${String(index)}`}
                  className={`rounded-sm px-1 py-0.5 font-medium ${
                    isMissing ? "bg-kumo-warning-tint text-kumo-warning" : "bg-kumo-info-tint text-kumo-link"
                  }`}
                >
                  {isMissing ? LABELS[part.field].label.toLowerCase() : values[part.field].trim()}
                </mark>
              );
            })}
            {more.trim() !== "" && `\n\n${more.trim()}`}
          </div>
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-kumo-line px-4 py-3">
            <span className={missing.length === 0 ? "text-kumo-subtle" : "text-kumo-warning"}>
              {missing.length === 0
                ? "Ready. Paste it in a new session of your AI."
                : `Fill in: ${missing.map((field) => LABELS[field].label.toLowerCase()).join(", ")}`}
            </span>
            <Button
              variant="primary"
              icon={isCopied ? CheckIcon : CopyIcon}
              disabled={text == null}
              onClick={() => {
                if (text != null) void capabilities.clipboard.writeText(text).then(() => setCopied(text));
              }}
            >
              {isCopied ? "Copied" : "Copy the prompt"}
            </Button>
          </div>
        </LayerCard>
      </div>
    </div>
  );
}
