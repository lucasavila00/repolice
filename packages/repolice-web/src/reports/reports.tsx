// The list of the reports, like an issue tracker: the filters, the verdicts, and the reports of each package together.
import type { Capabilities } from "@beff/diy";
import { Button, Empty, Input, LayerCard, Pagination, Select, Tabs } from "@cloudflare/kumo";
import { InertiaLink, navigate, visitLink } from "aula-inertia/react";

import { thousands } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import { CodeText } from "../code-text.tsx";
import type { Find, List, ReportRow, Sum, Verdict } from "../contract.ts";
import {
  type Counts,
  LEVEL_FINDS,
  LevelText,
  OUTDATED,
  STEPS,
  Status,
  VERDICTS,
  WAITS,
  counts,
  levelOf,
  levelWords,
  open,
  total,
  word,
} from "./verdict.tsx";

const isSet = (text: string | null | undefined): text is string => text != null && text !== "";

/** The link of a look has no empty filter. */
const filled = (find: Find): Find =>
  Object.fromEntries(Object.entries(find).filter(([, value]) => value != null && value !== ""));

/** If the sum is one of `find`, with no look at the verdict. `but` is a filter that does not count, for the choices of that filter. */
function fits(sum: Sum, find: Find, but?: "package" | "rule" | "level" | "waits" | null | undefined): boolean {
  const level = sum.verdict === "right" ? (sum.level ?? "unknown") : null;
  const of = { ...sum, level };
  return (
    sum.archived === (find.archived ?? false) &&
    (find.outdated == null || sum.outdated === find.outdated) &&
    (["package", "rule", "sentence", "level", "waits"] as const).every(
      (name) => name === but || !isSet(find[name]) || find[name] === of[name],
    )
  );
}

const WIDTH = "min-w-44 upto640:w-full upto640:min-w-0";

function Filters({
  capabilities,
  sums,
  find,
}: { readonly capabilities: Capabilities<AppInertia> } & { readonly sums: readonly Sum[]; readonly find: Find }) {
  const show = (next: Find): void =>
    navigate(
      capabilities,
      { to: "/reports", search: filled({ ...find, page: null, ...next }) },
      { preserveState: true, preserveScroll: true },
    );
  const choice = (label: string, all: string, name: "package" | "rule") => {
    const names = new Set(sums.filter((sum) => fits(sum, find, name)).map((sum) => sum[name]));
    const now = find[name];
    if (isSet(now)) names.add(now);
    return (
      <Select
        label={label}
        className={WIDTH}
        items={[{ value: "", label: all }, ...[...names].toSorted().map((value) => ({ value, label: value }))]}
        value={now ?? ""}
        // Another rule has other sentences.
        onValueChange={(value) => show(name === "rule" ? { rule: value, sentence: null } : { [name]: value })}
      />
    );
  };
  /** A choice with the number of its reports. `next` is the look with it. */
  const counted = <T extends string>(
    label: string,
    all: string,
    name: "level" | "waits",
    values: readonly T[],
    text: (value: T) => string,
    next: (value: T | null | undefined) => Find,
  ) => {
    const some = sums.filter((sum) => fits(sum, find, name));
    const count = (value: T): number =>
      total(counts(some.filter((sum) => fits(sum, { archived: find.archived, [name]: value }))));
    return (
      <Select
        label={label}
        className={WIDTH}
        items={[
          { value: "", label: all },
          ...values.map((value) => ({ value, label: `${text(value)} (${thousands(count(value))})` })),
        ]}
        value={find[name] ?? ""}
        onValueChange={(value) => show(next(values.find((one) => one === value)))}
      />
    );
  };
  return (
    <form
      className="flex flex-wrap items-end gap-3 upto640:grid upto640:grid-cols-2"
      onSubmit={(event) => {
        event.preventDefault();
        const text = new FormData(event.currentTarget).get("text");
        show({ text: typeof text === "string" ? text : null });
      }}
    >
      {choice("Package", "All packages", "package")}
      {choice("Rule", "All rules", "rule")}
      {counted(
        "Importance",
        "All",
        "level",
        LEVEL_FINDS,
        (level) => levelWords(levelOf(level))[0],
        // Only a checked report has one.
        (level) => ({ level, verdict: level == null ? find.verdict : "right" }),
      )}
      {counted(
        "Next step",
        "All",
        "waits",
        STEPS,
        (waits) => WAITS[waits][0],
        (waits) => ({ waits, verdict: null }),
      )}
      <div className="min-w-60 flex-1 upto640:col-span-2">
        <Input
          key={find.text ?? ""}
          label="Search"
          type="search"
          name="text"
          defaultValue={find.text ?? ""}
          placeholder="File, code, fact or reason"
          className="w-full"
        />
      </div>
      <Button type="submit" variant="primary">
        Search
      </Button>
      {find.outdated != null && (
        <div className="flex w-full flex-wrap items-center gap-2 upto640:col-span-2">
          <span>
            {find.outdated
              ? `Only: ${OUTDATED[0].toLowerCase()}. ${OUTDATED[1]}`
              : "Without those that are maybe corrected."}
          </span>
          <Button size="sm" variant="secondary" onClick={() => show({ outdated: null })}>
            Show all
          </Button>
        </div>
      )}
      {isSet(find.sentence) && (
        <div className="flex w-full flex-wrap items-center gap-2 upto640:col-span-2">
          <span>
            Only:{" "}
            <q>
              <CodeText text={find.sentence} />
            </q>
          </span>
          <Button size="sm" variant="secondary" onClick={() => show({ sentence: null })}>
            Show all sentences
          </Button>
        </div>
      )}
    </form>
  );
}

/** The sums of a package, such as "3 checked, 1 wrong". */
const sumText = (of: Counts): string =>
  VERDICTS.filter((verdict) => of[verdict] > 0)
    .map((verdict) => `${thousands(of[verdict])} ${word(verdict).toLowerCase()}`)
    .join(" · ");

function Finding({
  capabilities,
  row,
}: { readonly capabilities: Capabilities<AppInertia> } & { readonly row: ReportRow }) {
  return (
    <li className="flex items-start gap-4 border-t border-kumo-line px-4 py-3 upto640:flex-col upto640:gap-2">
      <span className="flex w-44 flex-none flex-col items-start gap-1 upto640:w-auto upto640:flex-row upto640:flex-wrap upto640:items-center">
        {row.verdict === "right" && <LevelText level={row.level} />}
        <Status row={row} />
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <InertiaLink
          capabilities={capabilities}
          to="/reports/{id}"
          params={{ id: row.id }}
          className="line-clamp-2 font-medium wrap-anywhere text-kumo-default hover:underline"
        >
          <CodeText text={row.fact} />
        </InertiaLink>
        <code className="truncate font-code text-[12px] text-kumo-subtle">{row.code.trim()}</code>
        <span className="text-[13px] wrap-anywhere text-kumo-subtle">
          #{row.id} · {row.file} · {row.rule}
        </span>
      </div>
    </li>
  );
}

export function Reports({
  capabilities,
  list,
  find,
}: { readonly capabilities: Capabilities<AppInertia> } & { readonly list: List; readonly find: Find }) {
  const isArchive = find.archived ?? false;
  const of = (archived: boolean) => list.sums.filter((sum) => fits(sum, { ...find, archived }));
  const sums = of(isArchive);
  const all = counts(of(false));
  const archived = total(counts(of(true)));
  // A wrong or a closed report can have a review again, so each verdict is in the list of a step.
  const first = isSet(find.waits) ? total(all) : open(all);
  const shown = isArchive ? archived : find.verdict == null ? first : all[find.verdict];
  const tab = (value: Verdict | "open" | "archived", name: string, count: number) => ({
    value,
    label: (
      <span>
        {name} <span className="text-kumo-subtle tabular-nums">{thousands(count)}</span>
      </span>
    ),
    nativeButton: false,
    render: (
      // oxlint-disable-next-line jsx-a11y-js/anchor-has-content -- the tab puts its label in it
      <a
        {...visitLink(capabilities, {
          to: "/reports",
          search: filled({
            ...find,
            verdict: value === "open" || value === "archived" ? null : value,
            archived: value === "archived" || null,
            page: null,
          }),
        })}
      />
    ),
  });
  return (
    <>
      <Filters capabilities={capabilities} sums={list.sums} find={find} />
      <Tabs
        variant="underline"
        aria-label="Verdict"
        value={isArchive ? "archived" : (find.verdict ?? "open")}
        listClassName="h-9.5 px-0.5 pt-2"
        tabs={[
          tab("open", isSet(find.waits) ? "All" : "Open", first),
          ...VERDICTS.map((verdict) => tab(verdict, word(verdict), all[verdict])),
          tab("archived", "Archived", archived),
        ]}
      />
      {isArchive && (
        <span className="text-kumo-subtle">
          repolice does not look at these packages now: <code>repolice.json</code> excludes them, or they or their rule
          are gone. Nothing is left to do here.
        </span>
      )}
      {list.rows.length === 0 ? (
        <Empty title="No reports here" />
      ) : (
        <>
          {[...Map.groupBy(list.rows, (row) => row.package)].map(([key, rows]) => (
            <LayerCard key={key} className="overflow-hidden">
              <h2 className="m-0 flex flex-wrap items-baseline justify-between gap-x-4 px-4 py-3 text-[14px] leading-5">
                <InertiaLink
                  capabilities={capabilities}
                  to="/package"
                  search={{ repository: rows[0]?.repository ?? "", package: key }}
                  className="font-semibold wrap-anywhere text-kumo-default hover:underline"
                >
                  {key}
                </InertiaLink>
                <span className="text-[13px] font-normal text-kumo-subtle">
                  {sumText(counts(sums.filter((sum) => sum.package === key)))}
                </span>
              </h2>
              <ul className="m-0 list-none p-0">
                {rows.map((row) => (
                  <Finding key={row.id} capabilities={capabilities} row={row} />
                ))}
              </ul>
            </LayerCard>
          ))}
          <Pagination
            page={list.page}
            perPage={list.pageSize}
            totalCount={shown}
            setPage={(page) => navigate(capabilities, { to: "/reports", search: filled({ ...find, page }) })}
          />
        </>
      )}
    </>
  );
}
