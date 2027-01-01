// The page components. contract.ts has the type of the props of each one.
import type { Capabilities } from "@beff/diy";
import { Banner, Button, ClipboardText, LinkButton, Text } from "@cloudflare/kumo";
import { usePoll } from "@inertiajs/react";
import { navigate, useAction, visitLink } from "aula-inertia/react";
import { PageHeader } from "aula-ui/page-header";
import { type ReactNode, useSyncExternalStore } from "react";

import { Board } from "./board/board.tsx";
import { Job } from "./board/job.tsx";
import type { AppCapability, AppInertia } from "./capabilities.ts";
import type { AuthorizeProps, ConnectProps, ErrorProps, JobProps, Look, QueueProps, WelcomeProps } from "./contract.ts";
import { Shell, Small } from "./shell.tsx";

type Bag<Of extends AppCapability = AppInertia> = { readonly capabilities: Capabilities<Of> };

/** Asks for the prop `only` again each five seconds. A reload that fails changes nothing: the next one comes. */
function useFresh(only: string): void {
  usePoll(5000, { only: [only], onHttpException: ({ status }) => status < 500, onNetworkError: () => false });
}

/** The link of a look has no empty filter. */
const query = (look: Look): Look =>
  Object.fromEntries(Object.entries(look).filter(([, value]) => value != null && value !== ""));

function QueuePage({ capabilities, email, board, look }: QueueProps & Bag<AppCapability>) {
  useFresh("board");
  const pause = useAction(capabilities, "/actions/queue/pause", {});
  const isDark = useSyncExternalStore(capabilities.mode.subscribe, capabilities.mode.isDark);
  const stays = { preserveState: true, preserveScroll: true };
  return (
    <Shell capabilities={capabilities} title="Queue" email={email}>
      <Board
        board={board}
        look={look}
        isDark={isDark}
        linkTo={(next) => visitLink(capabilities, { to: "/", search: query(next) })}
        linkToJob={(id) => visitLink(capabilities, { to: "/jobs/{id}", params: { id } })}
        onLook={(next) => navigate(capabilities, { to: "/", search: query(next) }, stays)}
        onPause={(queue, stop) => void pause.submit({ queue, stop }, stays)}
        isPausing={pause.pending}
      />
    </Shell>
  );
}

function JobPage({ capabilities, email, job }: JobProps & Bag) {
  useFresh("job");
  return (
    <Shell capabilities={capabilities} title={`#${String(job.row.id)}`} email={email}>
      <Job job={job} />
    </Shell>
  );
}

function Step({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section className="flex max-w-3xl flex-col gap-3">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      {children}
    </section>
  );
}

function ConnectPage({ capabilities, email, mcp }: ConnectProps & Bag) {
  return (
    <Shell capabilities={capabilities} title="Connect an AI" email={email}>
      <PageHeader title="Connect an AI" />
      <Step title="Claude Code">
        <ClipboardText text={`claude mcp add --scope user --transport http repolice ${mcp}`} />
        <span>Then run /mcp in Claude Code, and sign in.</span>
      </Step>
      <Step title="OpenCode">
        <ClipboardText text={`opencode mcp add --global --url ${mcp} repolice`} />
        <ClipboardText text="opencode mcp auth repolice" />
        <span>The second command opens the sign-in in your browser.</span>
      </Step>
      <Step title="Use it">
        <span>Say to your AI, in a checkout of the repository:</span>
        <ClipboardText text="Push the checks of this repository to repolice." />
        <ClipboardText text="Do the suspect tasks of repolice until the queue is empty, each one in its own new subagent." />
        <span className="text-kumo-subtle">A cheap model is enough for the suspect tasks.</span>
        <ClipboardText text="Do the review tasks of repolice until the queue is empty, each one in its own new subagent." />
        <span className="text-kumo-subtle">Use a strong model for the review tasks.</span>
      </Step>
    </Shell>
  );
}

function WelcomePage({ signIn }: WelcomeProps) {
  return (
    <Small title="repolice">
      <span>A linter whose rules are free-form text. AIs take its checks from this queue.</span>
      <LinkButton variant="primary" href={signIn}>
        Sign in
      </LinkButton>
    </Small>
  );
}

function ErrorPage({ capabilities, status, message }: ErrorProps & Bag) {
  return (
    <Small title={`Error ${String(status)}`}>
      <span className="wrap-anywhere">{message}</span>
      <LinkButton variant="secondary" {...visitLink(capabilities, { to: "/" })}>
        Home
      </LinkButton>
    </Small>
  );
}

/** The consent of a person to an MCP client. The form is a plain post: its answer goes out of the app. */
function AuthorizePage({ client, redirectHost, local, handle }: AuthorizeProps) {
  return (
    <Small title={`Allow ${client}?`}>
      <span>It can take tasks of the queue and answer them, with your name.</span>
      <span>
        The app chose this name itself. It gets the access at <strong>{redirectHost}</strong>.
      </span>
      {local && (
        <Banner
          variant="alert"
          title="An app on your computer"
          description="Allow it only if you started this sign-in from that app just now."
        />
      )}
      <form method="post" action="/authorize" className="flex gap-2">
        <input type="hidden" name="handle" value={handle} />
        <Button type="submit" variant="primary" name="decision" value="allow">
          Allow
        </Button>
        <Button type="submit" variant="secondary" name="decision" value="deny">
          Deny
        </Button>
      </form>
    </Small>
  );
}

export const pages = {
  Queue: QueuePage,
  Job: JobPage,
  Connect: ConnectPage,
  Welcome: WelcomePage,
  Error: ErrorPage,
  Authorize: AuthorizePage,
};
