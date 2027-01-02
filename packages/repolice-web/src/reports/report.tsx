// One report: what it says, what the review says, and where the code is.
import type { Capabilities } from "@beff/diy";
import { LayerCard, LinkButton, Text } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";
import { PageHeader } from "aula-ui/page-header";
import type { ReactNode } from "react";

import { moment } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import { CodeText } from "../code-text.tsx";
import type { Finding } from "../contract.ts";
import { VerdictBadge, levelWords } from "./verdict.tsx";

/** A file of the newest main branch: the line can be at another place now. */
const github = (repository: string, path: string): string =>
  `https://github.com/${[...repository.split("/"), "blob", "HEAD", ...path.split("/")].map(encodeURIComponent).join("/")}`;

function Part({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section className="flex flex-col gap-1">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      <div className="wrap-anywhere whitespace-pre-wrap">{children}</div>
    </section>
  );
}

export function Report({
  capabilities,
  report,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly report: Finding;
}) {
  const { repository, package: folder, rule, file, verdict, why } = report;
  const path = folder === "." ? file : `${folder}/${file}`;
  return (
    <>
      <PageHeader
        title={`Report #${String(report.id)}`}
        tag={<VerdictBadge verdict={verdict} />}
        below={
          <InertiaLink
            capabilities={capabilities}
            to="/reports"
            search={{ repository, package: folder }}
            className="text-kumo-subtle hover:underline"
          >
            {folder}
          </InertiaLink>
        }
      />
      <LayerCard className="flex max-w-4xl flex-col gap-5 p-4">
        <section className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-code text-[13px] wrap-anywhere">{path}</span>
            <LinkButton
              size="sm"
              variant="secondary"
              href={github(repository, path)}
              target="_blank"
              rel="noopener noreferrer"
            >
              Open on GitHub
            </LinkButton>
          </div>
          <pre className="m-0 rounded-lg bg-kumo-tint p-3 font-code text-[13px] leading-6 wrap-anywhere whitespace-pre-wrap">
            {report.code.trim()}
          </pre>
        </section>
        <Part title="What is wrong">
          <CodeText text={report.fact} />
        </Part>
        <Part title="The rule">
          <q>
            <CodeText text={report.sentence} />
          </q>{" "}
          <a
            href={github(repository, `repolice/rules/${rule}.md`)}
            target="_blank"
            rel="noopener noreferrer"
            className="text-kumo-link underline"
          >
            {rule}
          </a>
        </Part>
        <Part title="The review">{why == null ? "No review looked at it." : <CodeText text={why} />}</Part>
        {verdict === "right" && <Part title="The level">{levelWords(report.level).join(": ")}</Part>}
        <span className="text-[13px] text-kumo-subtle">
          Found {moment(report.foundAt)}
          {report.reviewedAt != null && `, reviewed ${moment(report.reviewedAt)}`}
        </span>
      </LayerCard>
      {verdict === "right" && (
        <span className="max-w-4xl text-kumo-subtle">
          A new review closes it, after a correction of the code. To keep the code as it is, write why in{" "}
          <code className="font-code text-[12px]">{folder === "." ? "" : `${folder}/`}repolice-judgements.md</code>.
        </span>
      )}
    </>
  );
}
