// What each page of a person is in: the bar with the repository, then one column.
import type { Capabilities } from "@beff/diy";
import { Button, Select } from "@cloudflare/kumo";
import { Head } from "@inertiajs/react";
import { InertiaLink, navigate, useAction, visitLink } from "aula-inertia/react";
import type { ReactNode } from "react";

import type { AppInertia } from "./capabilities.ts";

const LINK =
  "rounded-md px-2 py-1.5 font-medium text-kumo-subtle no-underline hover:bg-kumo-tint aria-[current]:bg-kumo-tint aria-[current]:text-kumo-default";

const PARTS = ["Overview", "Reports", "Queue", "Activity", "Connect"] as const;

/** A part of the menu. */
export type MenuPart = (typeof PARTS)[number];

/** The page of each part, for one repository. The queue of a repository has its name. */
const PAGES = {
  Overview: (repository: string) => ({ to: "/overview", search: { repository } }) as const,
  Reports: (repository: string) => ({ to: "/reports", search: { repository } }) as const,
  Queue: (repository: string) => ({ to: "/queue", search: { queue: repository } }) as const,
  Activity: (repository: string) => ({ to: "/activity", search: { repository } }) as const,
  Connect: (repository: string) => ({ to: "/connect", search: { repository } }) as const,
};

export function Shell({
  capabilities,
  title,
  part,
  email,
  repositories,
  repository,
  children,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly title: string;
  /** The part of the menu that the page is in. Null: the home. */
  readonly part: MenuPart | null | undefined;
  readonly email: string;
  readonly repositories: readonly string[];
  /** The one that the page is about. */
  readonly repository: string | null | undefined;
  readonly children: ReactNode;
}) {
  const signOut = useAction(capabilities, "/actions/sign-out", {});
  return (
    <div className="isolate min-h-dvh font-app text-[14px] leading-5">
      <Head title={title} />
      <header className="border-b border-kumo-line bg-kumo-base">
        <div className="mx-auto flex min-h-12 max-w-[1360px] flex-wrap items-center gap-x-2 px-10 py-1.5 upto640:px-4">
          <InertiaLink capabilities={capabilities} to="/" className="mr-2 font-bold text-kumo-default no-underline">
            repolice
          </InertiaLink>
          {repository != null && repositories.length < 2 && <span className="mr-2 wrap-anywhere">{repository}</span>}
          {repository != null && repositories.length > 1 && (
            <Select
              aria-label="Repository"
              className="mr-2 max-w-60"
              items={repositories.map((name) => ({ value: name, label: name }))}
              value={repository}
              // The same part of the other repository.
              onValueChange={(name) => {
                if (name != null) navigate(capabilities, PAGES[part ?? "Overview"](name));
              }}
            />
          )}
          <nav className="flex flex-1 gap-1 whitespace-nowrap upto640:-mx-2 upto640:order-last upto640:basis-full">
            {repository == null
              ? (["Activity", "Connect"] as const).map((name) => (
                  <InertiaLink
                    key={name}
                    capabilities={capabilities}
                    to={name === "Activity" ? "/activity" : "/connect"}
                    aria-current={name === part ? "page" : undefined}
                    className={LINK}
                  >
                    {name}
                  </InertiaLink>
                ))
              : PARTS.map((name) => (
                  <a
                    key={name}
                    {...visitLink(capabilities, PAGES[name](repository))}
                    aria-current={name === part ? "page" : undefined}
                    className={LINK}
                  >
                    {name}
                  </a>
                ))}
          </nav>
          <span className="min-w-0 truncate text-kumo-subtle upto640:flex-1 upto640:text-right">{email}</span>
          <Button variant="ghost" disabled={signOut.pending} onClick={() => void signOut.submit({})}>
            Sign out
          </Button>
        </div>
      </header>
      <main className="mx-auto flex max-w-[1360px] flex-col gap-4 px-10 pt-6 pb-16 upto640:px-4">{children}</main>
    </div>
  );
}

/** A page with one message, for a person with no sign-in too. */
export function Small({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <main className="mx-auto flex max-w-[560px] flex-col items-start gap-4 px-4 py-16 font-app text-[14px] leading-5">
      <h1 className="m-0 text-[28px] leading-9 font-bold">{title}</h1>
      {children}
    </main>
  );
}
