// One report: what it says, what the review says, and where the code is.
import type { Capabilities } from "@beff/diy";
import { Badge, LayerCard, LinkButton, Text } from "@cloudflare/kumo";
import { InertiaLink } from "aula-inertia/react";
import { PageHeader } from "aula-ui/page-header";
import type { ReactNode } from "react";

import { moment } from "../board/texts.ts";
import type { AppInertia } from "../capabilities.ts";
import { CodeText } from "../code-text.tsx";
import type { Finding, Review } from "../contract.ts";
import { github, history } from "./github.ts";
import { LevelText, OUTDATED, Status, VerdictBadge, WAITS, levelWords, word } from "./verdict.tsx";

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

/** What one of the two reviews says. */
function OneReview({ name, review }: { readonly name: string; readonly review: Review }) {
  const { verdict, level, why, model } = review;
  return (
    <li className="flex flex-col gap-1 rounded-lg bg-kumo-tint p-3">
      <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <strong className="font-semibold">{name}</strong>
        <VerdictBadge verdict={verdict} name={verdict === "right" ? "Right" : word(verdict)} />
        {verdict === "right" && <LevelText level={level} />}
        {model != null && <span className="text-[13px] text-kumo-subtle">{model}</span>}
      </span>
      <span>
        <CodeText text={why} />
      </span>
    </li>
  );
}

export function Report({
  capabilities,
  report,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly report: Finding;
}) {
  const { repository, package: folder, rule, file, verdict, why, waits, reviews } = report;
  const path = folder === "." ? file : `${folder}/${file}`;
  return (
    <>
      <PageHeader
        title={`Report #${String(report.id)}`}
        tag={
          <span className="flex flex-wrap items-center gap-2">
            <Status row={report} />
            {report.archived && (
              <span title="repolice does not look at its package with its rule now.">
                <Badge variant="neutral">Archived</Badge>
              </span>
            )}
          </span>
        }
        below={
          <InertiaLink
            capabilities={capabilities}
            to="/package"
            search={{ repository, package: folder }}
            className="text-kumo-subtle hover:underline"
          >
            {folder}
          </InertiaLink>
        }
      />
      <LayerCard className="flex max-w-4xl flex-col gap-5 p-4">
        <Part title="What is wrong">
          <CodeText text={report.fact} />
        </Part>
        {verdict === "right" && (
          <Part title="How important it is">
            <LevelText level={report.level} /> · {levelWords(report.level)[1]}
          </Part>
        )}
        {report.outdated && (
          <Part title="It is maybe corrected">
            {OUTDATED[1]} The next look says if the change touches this report, and then a review closes it or keeps it.{" "}
            <a
              href={history(repository, path)}
              target="_blank"
              rel="noopener noreferrer"
              className="text-kumo-link underline"
            >
              The changes of the file
            </a>
          </Part>
        )}
        {waits != null && (
          <Part title="What happens next">
            {WAITS[waits][1]}
            {reviews.length > 0 && (
              <ol className="m-0 mt-2 flex list-none flex-col gap-2 p-0">
                {reviews.map((review, index) => (
                  // oxlint-disable-next-line react/no-array-index-key -- the two never move
                  <OneReview key={index} name={index === 0 ? "First review" : "Second review"} review={review} />
                ))}
              </ol>
            )}
          </Part>
        )}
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
        {why != null && (
          <Part title={waits == null ? "Why the reviews say this" : "Why it has its verdict until then"}>
            <CodeText text={why} />
          </Part>
        )}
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
