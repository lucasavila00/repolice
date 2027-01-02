// The page components. contract.ts has the type of the props of each one.
import type { Capabilities } from "@beff/diy";
import { Banner, Button, ClipboardText, LayerCard, LinkButton, Text } from "@cloudflare/kumo";
import { usePoll } from "@inertiajs/react";
import { navigate, useAction, visitLink } from "aula-inertia/react";
import { PageHeader } from "aula-ui/page-header";
import { type ReactNode, useSyncExternalStore } from "react";

import { Activity } from "./activity/activity.tsx";
import { Board } from "./board/board.tsx";
import { Job } from "./board/job.tsx";
import { thousands } from "./board/texts.ts";
import type { AppInertia, ClipboardCapability, ModeCapability } from "./capabilities.ts";
import type {
  ActivityProps,
  AuthorizeProps,
  ConnectProps,
  ErrorProps,
  HomeProps,
  JobProps,
  Look,
  OverviewProps,
  PackageProps,
  QueueProps,
  ReportProps,
  ReportsProps,
  WelcomeProps,
} from "./contract.ts";
import { PromptBuilder } from "./prompt/prompt-builder.tsx";
import { Home } from "./reports/home.tsx";
import { Overview, Pushed } from "./reports/overview.tsx";
import { Package } from "./reports/package.tsx";
import { Report } from "./reports/report.tsx";
import { Reports } from "./reports/reports.tsx";
import { Shell, Small } from "./shell.tsx";

/** Asks for the props `only` again each five seconds. A reload that fails changes nothing: the next one comes. */
function useFresh(...only: readonly string[]): void {
  usePoll(5000, { only: [...only], onHttpException: ({ status }) => status < 500, onNetworkError: () => false });
}

/** The link of a look has no empty filter. */
const query = (look: Look): Look =>
  Object.fromEntries(Object.entries(look).filter(([, value]) => value != null && value !== ""));

const useIsDark = (capabilities: Capabilities<ModeCapability>): boolean =>
  useSyncExternalStore(capabilities.mode.subscribe, capabilities.mode.isDark);

function HomePage({
  capabilities,
  email,
  list,
  sums,
}: HomeProps & { readonly capabilities: Capabilities<AppInertia | ModeCapability> }) {
  useFresh("list", "sums");
  const isDark = useIsDark(capabilities);
  return (
    <Shell
      capabilities={capabilities}
      title="Repositories"
      part={null}
      email={email}
      repositories={[]}
      repository={null}
    >
      <Home capabilities={capabilities} list={list} sums={sums} isDark={isDark} />
    </Shell>
  );
}

function OverviewPage({
  capabilities,
  email,
  repositories,
  checks,
  lastPush,
  sums,
  of,
}: OverviewProps & { readonly capabilities: Capabilities<AppInertia | ModeCapability> }) {
  useFresh("sums", "checks", "lastPush");
  const isDark = useIsDark(capabilities);
  return (
    <Shell
      capabilities={capabilities}
      title="Overview"
      part="Overview"
      email={email}
      repositories={repositories}
      repository={of.repository}
    >
      {lastPush != null && <Pushed repository={of.repository ?? ""} last={lastPush} />}
      <Overview capabilities={capabilities} checks={checks} sums={sums} of={of} isDark={isDark} />
    </Shell>
  );
}

function PackagePage({
  capabilities,
  email,
  repositories,
  now,
  looks,
  sums,
  of,
}: PackageProps & { readonly capabilities: Capabilities<AppInertia | ModeCapability> }) {
  useFresh("now", "looks", "sums");
  const isDark = useIsDark(capabilities);
  return (
    <Shell
      capabilities={capabilities}
      title={of.package}
      part="Overview"
      email={email}
      repositories={repositories}
      repository={of.repository}
    >
      <Package capabilities={capabilities} now={now} looks={looks} sums={sums} of={of} isDark={isDark} />
    </Shell>
  );
}

function ReportsPage({
  capabilities,
  email,
  repositories,
  list,
  find,
}: ReportsProps & { readonly capabilities: Capabilities<AppInertia> }) {
  useFresh("list");
  return (
    <Shell
      capabilities={capabilities}
      title="Reports"
      part="Reports"
      email={email}
      repositories={repositories}
      repository={find.repository}
    >
      <Reports capabilities={capabilities} list={list} find={find} />
    </Shell>
  );
}

function ReportPage({
  capabilities,
  email,
  repositories,
  report,
}: ReportProps & { readonly capabilities: Capabilities<AppInertia> }) {
  useFresh("report");
  return (
    <Shell
      capabilities={capabilities}
      title={`Report #${String(report.id)}`}
      part="Reports"
      email={email}
      repositories={repositories}
      repository={report.repository}
    >
      <Report capabilities={capabilities} report={report} />
    </Shell>
  );
}

function QueuePage({
  capabilities,
  email,
  repositories,
  needLook,
  board,
  look,
}: QueueProps & { readonly capabilities: Capabilities<AppInertia | ModeCapability> }) {
  useFresh("board", "needLook");
  const pause = useAction(capabilities, "/actions/queue/pause", {});
  const isDark = useIsDark(capabilities);
  const stays = { preserveState: true, preserveScroll: true };
  return (
    <Shell
      capabilities={capabilities}
      title="Queue"
      part="Queue"
      email={email}
      repositories={repositories}
      repository={look.queue}
    >
      {/* No job waits for these checks: without this line, an empty queue looks as if there is nothing to do. */}
      <LayerCard className="flex flex-wrap gap-x-2 px-4 py-3">
        <strong>
          {needLook === 1
            ? "1 check waits for a suspect look"
            : `${thousands(needLook)} checks wait for a suspect look`}
        </strong>
        <span className="text-kumo-subtle">
          A suspect job is made when an AI asks for it, so these are not in the list below.
        </span>
      </LayerCard>
      <Board
        board={board}
        look={look}
        isDark={isDark}
        linkTo={(next) => visitLink(capabilities, { to: "/queue", search: query(next) })}
        linkToJob={(id) => visitLink(capabilities, { to: "/jobs/{id}", params: { id } })}
        onLook={(next) => navigate(capabilities, { to: "/queue", search: query(next) }, stays)}
        onPause={(queue, stop) => void pause.submit({ queue, stop }, stays)}
        isPausing={pause.pending}
      />
    </Shell>
  );
}

function JobPage({
  capabilities,
  email,
  repositories,
  job,
}: JobProps & { readonly capabilities: Capabilities<AppInertia> }) {
  useFresh("job");
  return (
    <Shell
      capabilities={capabilities}
      title={`#${String(job.row.id)}`}
      part="Queue"
      email={email}
      repositories={repositories}
      repository={job.row.queue}
    >
      <Job job={job} />
    </Shell>
  );
}

function ActivityPage({
  capabilities,
  email,
  repositories,
  calls,
  find,
}: ActivityProps & { readonly capabilities: Capabilities<AppInertia> }) {
  useFresh("calls");
  // A call can name a repository that is not there.
  const repository = repositories.find((name) => name === find.repository);
  return (
    <Shell
      capabilities={capabilities}
      title="Activity"
      part="Activity"
      email={email}
      repositories={repositories}
      repository={repository}
    >
      <Activity capabilities={capabilities} calls={calls} find={find} />
    </Shell>
  );
}

function Step({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section className="flex max-w-5xl min-w-0 flex-col gap-3">
      <Text variant="heading" as="h2">
        {title}
      </Text>
      {children}
    </section>
  );
}

function ConnectPage({
  capabilities,
  email,
  repositories,
  mcp,
  of,
}: ConnectProps & { readonly capabilities: Capabilities<AppInertia | ClipboardCapability> }) {
  const repository = of.repository ?? (repositories.length === 1 ? repositories[0] : null);
  return (
    <Shell
      capabilities={capabilities}
      title="Connect an AI"
      part="Connect"
      email={email}
      repositories={repositories}
      repository={repository}
    >
      <PageHeader title="Connect an AI" />
      <div className="grid max-w-5xl grid-cols-[repeat(auto-fit,minmax(min(20rem,100%),1fr))] gap-x-4 gap-y-6">
        <Step title="Claude Code, one time">
          <ClipboardText text={`claude mcp add --scope user --transport http repolice ${mcp}`} />
          <span className="text-kumo-subtle">Then run /mcp in Claude Code, and sign in.</span>
        </Step>
        <Step title="OpenCode, one time">
          <ClipboardText text={`opencode mcp add --global --url ${mcp} repolice`} />
          <ClipboardText text="opencode mcp auth repolice" />
          <span className="text-kumo-subtle">The second command opens the sign-in in your browser.</span>
        </Step>
      </div>
      <Step title="Give it work">
        <span>Choose the work, fill in the orange places, and give the text to your AI.</span>
        <PromptBuilder key={repository} capabilities={capabilities} repository={repository ?? ""} />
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

function ErrorPage({
  capabilities,
  status,
  message,
}: ErrorProps & { readonly capabilities: Capabilities<AppInertia> }) {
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
  Home: HomePage,
  Overview: OverviewPage,
  Package: PackagePage,
  Reports: ReportsPage,
  Report: ReportPage,
  Queue: QueuePage,
  Job: JobPage,
  Activity: ActivityPage,
  Connect: ConnectPage,
  Welcome: WelcomePage,
  Error: ErrorPage,
  Authorize: AuthorizePage,
};
