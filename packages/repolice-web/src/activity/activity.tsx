// The log of the calls: what each AI asked, and what it got. The server never sends a ticket or the prompt of a task.
import type { Capabilities } from "@beff/diy";
import { Badge, Empty, LayerCard, Pagination, Select, Tabs } from "@cloudflare/kumo";
import { InertiaLink, navigate, visitLink } from "aula-inertia/react";

import { JsonTree } from "../board/json-tree.tsx";
import { ago, moment, thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import type { Call, CallFind, CallSum, Calls, Ending } from "../contract.ts";

const ENDINGS: readonly Ending[] = ["ok", "empty", "refused", "invalid", "error"];
const FAILED: readonly Ending[] = ["refused", "invalid", "error"];

const WORDS: Readonly<Record<Ending, readonly [word: string, look: "success" | "neutral" | "warning" | "error"]>> = {
  ok: ["OK", "success"],
  empty: ["No task", "neutral"],
  refused: ["Refused", "warning"],
  invalid: ["Wrong input", "error"],
  error: ["Error", "error"],
};

const isSet = (text: string | null | undefined): text is string => text != null && text !== "";

/** The link of a look has no empty filter. */
const filled = (find: CallFind): CallFind =>
  Object.fromEntries(Object.entries(find).filter(([, value]) => value != null && value !== ""));

/** If the sum is one of `find`. `but` is a filter that does not count, for the choices of that filter. */
function fits(sum: CallSum, find: CallFind, but?: "repository" | "tool" | "model" | null | undefined): boolean {
  return (["repository", "tool", "model"] as const).every(
    (name) => name === but || !isSet(find[name]) || find[name] === sum[name],
  );
}

function Filters({
  capabilities,
  sums,
  find,
}: { readonly capabilities: Capabilities<AppInertia> } & {
  readonly sums: readonly CallSum[];
  readonly find: CallFind;
}) {
  const choice = (label: string, all: string, name: "repository" | "tool" | "model") => {
    const names = new Set(sums.filter((sum) => fits(sum, find, name)).map((sum) => sum[name]));
    const now = find[name];
    names.add(now);
    return (
      <Select
        label={label}
        className="min-w-44 upto640:w-full"
        items={[
          { value: "", label: all },
          ...[...names]
            .filter(isSet)
            .toSorted()
            .map((value) => ({ value, label: value })),
        ]}
        value={now ?? ""}
        onValueChange={(value) =>
          navigate(
            capabilities,
            { to: "/activity", search: filled({ ...find, page: null, [name]: value }) },
            { preserveState: true, preserveScroll: true },
          )
        }
      />
    );
  };
  return (
    <div className="flex flex-wrap items-end gap-3">
      {choice("Repository", "All repositories", "repository")}
      {choice("Tool", "All tools", "tool")}
      {choice("Model", "All models", "model")}
    </div>
  );
}

function Row({
  capabilities,
  call,
  now,
}: { readonly capabilities: Capabilities<AppInertia> } & { readonly call: Call; readonly now: string }) {
  const [word, look] = WORDS[call.ending];
  const about = [call.repository, call.model, call.person].filter(isSet);
  return (
    <li className="flex items-start gap-4 border-t border-kumo-line px-4 py-3 first:border-t-0 upto640:flex-col upto640:gap-2">
      <span className="w-28 flex-none">
        <Badge variant={look} appearance="dot">
          {word}
        </Badge>
      </span>
      <div className="flex w-full min-w-0 flex-1 flex-col gap-1">
        <span className="line-clamp-2 wrap-anywhere">
          <strong className="font-semibold">{call.tool}</strong> {call.said}
        </span>
        <span className="text-[13px] wrap-anywhere text-kumo-subtle">
          <span title={moment(call.calledAt)}>{ago(call.calledAt, now)}</span>
          {about.map((text) => ` · ${text}`)}
          {call.job != null && (
            <>
              {" · "}
              {call.hasJob ? (
                <InertiaLink
                  capabilities={capabilities}
                  to="/jobs/{id}"
                  params={{ id: call.job }}
                  className="text-kumo-link hover:underline"
                >
                  Job #{call.job}
                </InertiaLink>
              ) : (
                `Job #${String(call.job)}, which is gone`
              )}
            </>
          )}
        </span>
        <details>
          <summary className="w-fit cursor-pointer text-[13px] text-kumo-subtle">Input and answer</summary>
          <div className="flex flex-col gap-2 pt-2">
            <span className="text-[13px] text-kumo-subtle">{moment(call.calledAt)}</span>
            <JsonTree value={call.input} />
            <LayerCard className="p-4 font-code text-[13px] leading-6 wrap-anywhere whitespace-pre-wrap">
              {call.said}
            </LayerCard>
          </div>
        </details>
      </div>
    </li>
  );
}

export function Activity({
  capabilities,
  calls,
  find,
}: { readonly capabilities: Capabilities<AppInertia> } & { readonly calls: Calls; readonly find: CallFind }) {
  const sums = calls.sums.filter((sum) => fits(sum, find));
  const count = (endings: readonly Ending[]): number =>
    sums.filter((sum) => endings.includes(sum.ending)).reduce((all, sum) => all + sum.count, 0);
  const tabs = [
    { value: "all", show: null, word: "All", endings: ENDINGS },
    { value: "failed", show: "failed", word: "Failed", endings: FAILED },
    ...ENDINGS.map((ending) => ({ value: ending, show: ending, word: WORDS[ending][0], endings: [ending] })),
  ] as const;
  const value = find.show ?? "all";
  return (
    <>
      <Filters capabilities={capabilities} sums={calls.sums} find={find} />
      <Tabs
        variant="underline"
        aria-label="How the call ended"
        value={value}
        listClassName="h-9.5 px-0.5 pt-2"
        tabs={tabs.map((tab) => ({
          value: tab.value,
          label: (
            <span>
              {tab.word} <span className="text-kumo-subtle tabular-nums">{thousands(count(tab.endings))}</span>
            </span>
          ),
          nativeButton: false,
          render: (
            // oxlint-disable-next-line jsx-a11y-js/anchor-has-content -- the tab puts its label in it
            <a
              {...visitLink(capabilities, { to: "/activity", search: filled({ ...find, show: tab.show, page: null }) })}
            />
          ),
        }))}
      />
      {calls.rows.length === 0 ? (
        <Empty title="No calls here" />
      ) : (
        <>
          <LayerCard className="overflow-hidden">
            <ul className="m-0 list-none p-0">
              {calls.rows.map((call) => (
                <Row key={call.id} capabilities={capabilities} call={call} now={calls.now} />
              ))}
            </ul>
          </LayerCard>
          <Pagination
            page={calls.page}
            perPage={calls.pageSize}
            totalCount={count(tabs.find((tab) => tab.value === value)?.endings ?? ENDINGS)}
            setPage={(page) => navigate(capabilities, { to: "/activity", search: filled({ ...find, page }) })}
          />
        </>
      )}
    </>
  );
}
