// What each page of a person is in: the bar, then one column.
import type { Capabilities } from "@beff/diy";
import { Button } from "@cloudflare/kumo";
import { Head } from "@inertiajs/react";
import { InertiaLink, useAction } from "aula-inertia/react";
import type { ReactNode } from "react";

import type { AppInertia } from "./capabilities.ts";

const LINK =
  "rounded-md px-2 py-1.5 font-medium text-kumo-subtle no-underline hover:bg-kumo-tint aria-[current]:bg-kumo-tint aria-[current]:text-kumo-default";

const LINKS = [
  ["/", "Overview"],
  ["/reports", "Reports"],
  ["/queue", "Queue"],
  ["/connect", "Connect"],
] as const;

/** A part of the menu. */
export type MenuPart = (typeof LINKS)[number][1];

export function Shell({
  capabilities,
  title,
  part,
  email,
  children,
}: {
  readonly capabilities: Capabilities<AppInertia>;
  readonly title: string;
  /** The part of the menu that the page is in. */
  readonly part: MenuPart;
  readonly email: string;
  readonly children: ReactNode;
}) {
  const signOut = useAction(capabilities, "/actions/sign-out", {});
  return (
    <div className="isolate min-h-dvh font-app text-[14px] leading-5">
      <Head title={title} />
      <header className="border-b border-kumo-line bg-kumo-base">
        <div className="mx-auto flex min-h-12 max-w-[1360px] flex-wrap items-center gap-x-2 px-10 py-1.5 upto640:px-4">
          <strong className="mr-2">repolice</strong>
          <nav className="flex flex-1 gap-1 whitespace-nowrap upto640:-mx-2 upto640:order-last upto640:basis-full">
            {LINKS.map(([to, name]) => (
              <InertiaLink
                key={to}
                capabilities={capabilities}
                to={to}
                aria-current={name === part ? "page" : undefined}
                className={LINK}
              >
                {name}
              </InertiaLink>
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
