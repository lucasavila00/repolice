import type { Meta, StoryObj } from "@storybook/react-vite";
import { userEvent, within } from "storybook/test";

import type { Finding } from "../src/contract.ts";
import { pages } from "../src/pages.tsx";
import {
  BOARD,
  MANY,
  REPORTS,
  REPOSITORIES,
  SHOP,
  calls,
  checks,
  disagreed,
  list,
  looks,
  sums,
  unreviewed,
} from "./data.ts";
import { PageStory } from "./page-story.tsx";

const meta = { title: "Pages" } satisfies Meta;

export default meta;

type Story = StoryObj<typeof meta>;

const email = "ana@example.com";
const aula = "lucasavila00/aula";
const shared = { email, repositories: REPOSITORIES };
const of = { repository: aula };
const MCP = "https://repolice.example.com/mcp";
const lastPush = {
  at: "2027-01-02T10:13:12Z",
  now: "2027-01-02T10:31:40Z",
  commit: "27a99a5145486431470ccd728c8cc4ca804d43be",
};
const open = ["right", "initial"] as const;

const HOME = [
  { name: "acme/shop", isPaused: true, needLook: 9, openTasks: 3 },
  { name: aula, isPaused: false, needLook: 84, openTasks: 11 },
  { name: "acme/website", isPaused: false, needLook: 0, openTasks: 31 },
];
export const Home: Story = {
  render: () => <PageStory page={pages.Home} props={{ email, list: HOME, sums: sums([...SHOP, ...MANY]) }} />,
};
export const HomeEmpty: Story = {
  render: () => <PageStory page={pages.Home} props={{ email, list: [], sums: [] }} />,
};
export const Overview: Story = {
  render: () => (
    <PageStory
      page={pages.Overview}
      props={{ ...shared, checks: checks(0.4, REPORTS), lastPush, sums: sums(REPORTS), of }}
    />
  ),
};
/** As many reports as a real repository has. */
export const OverviewOfManyReports: Story = {
  render: () => (
    <PageStory page={pages.Overview} props={{ ...shared, checks: checks(0.4, MANY), lastPush, sums: sums(MANY), of }} />
  ),
};
/** The suspect tasks run, and no review did anything. */
export const OverviewWithNoReview: Story = {
  render: () => (
    <PageStory
      page={pages.Overview}
      props={{ ...shared, checks: checks(0.4, REPORTS), lastPush, sums: sums(unreviewed(REPORTS.slice(0, 9))), of }}
    />
  ),
};
/** An install with one repository has no choice in the bar. */
export const OverviewOfTheOnlyOne: Story = {
  render: () => (
    <PageStory
      page={pages.Overview}
      props={{ email, repositories: [aula], checks: checks(0, REPORTS), lastPush, sums: sums(REPORTS), of }}
    />
  ),
};
export const OverviewEmpty: Story = {
  render: () => (
    <PageStory page={pages.Overview} props={{ ...shared, checks: checks(0.4, REPORTS), lastPush, sums: [], of }} />
  ),
};
const RUNTIME = "crates/aula-runtime";
export const Package: Story = {
  render: () => (
    <PageStory
      page={pages.Package}
      props={{
        ...shared,
        now: "2027-01-01T15:00:00Z",
        looks: looks(RUNTIME),
        sums: sums(MANY.filter((report) => report.package === RUNTIME)),
        of: { ...of, package: RUNTIME },
      }}
    />
  ),
};
export const Reports: Story = {
  render: () => <PageStory page={pages.Reports} props={{ ...shared, list: list(REPORTS, open), find: of }} />,
};
export const ReportsOfManyReports: Story = {
  render: () => <PageStory page={pages.Reports} props={{ ...shared, list: list(MANY, open), find: of }} />,
};
/** From the number on the overview. */
export const ReportsThatDisagree: Story = {
  render: () => {
    const rows = [...disagreed("right").slice(0, 2), ...disagreed("initial").slice(0, 3)];
    const others = REPORTS.filter(({ id }) => !rows.some((row) => row.id === id));
    return (
      <PageStory
        page={pages.Reports}
        props={{
          ...shared,
          list: { ...list(rows, open), sums: sums([...others, ...rows]) },
          find: { ...of, waits: "decision" as const },
        }}
      />
    );
  },
};
/** From a cell of the heatmap. */
export const ReportsOfOneSentence: Story = {
  render: () => {
    const [sum] = sums(REPORTS);
    const find = { repository: aula, package: sum?.package, rule: sum?.rule, sentence: sum?.sentence };
    const rows = REPORTS.filter((report) => report.package === find.package && report.rule === find.rule);
    return (
      <PageStory
        page={pages.Reports}
        props={{ ...shared, list: { ...list(REPORTS, open), rows: rows.slice(0, 1) }, find }}
      />
    );
  },
};
/** `repolice.json` excludes their packages. */
const ARCHIVED = REPORTS.slice(0, 5).map((one) => ({
  ...one,
  archived: true,
  waits: null,
  outdated: false,
  verdict: "closed" as const,
  level: null,
}));
export const ReportsArchived: Story = {
  render: () => (
    <PageStory
      page={pages.Reports}
      props={{
        ...shared,
        list: { ...list(ARCHIVED, ["closed"]), sums: sums([...REPORTS.slice(5), ...ARCHIVED]) },
        find: { ...of, archived: true },
      }}
    />
  ),
};
export const ReportsEmpty: Story = {
  render: () => <PageStory page={pages.Reports} props={{ ...shared, list: list([], open), find: of }} />,
};
const report = (verdict: string, reports: readonly Finding[]): Story => ({
  render: () => {
    const found = reports.find((one) => one.verdict === verdict);
    return found == null ? (
      <p>No such report.</p>
    ) : (
      <PageStory page={pages.Report} props={{ ...shared, report: found }} />
    );
  },
});
export const ReportChecked: Story = report("right", REPORTS);
export const ReportNotReviewed: Story = report("initial", REPORTS);
export const ReportWrong: Story = report("wrong", REPORTS);
export const ReportReviewsDisagree: Story = report("initial", disagreed("initial"));
/** A checked report that the reviews looked at again keeps its verdict until the decision. */
export const ReportCheckedReviewsDisagree: Story = report("right", disagreed("right"));
export const Queue: Story = {
  render: () => (
    <PageStory page={pages.Queue} props={{ ...shared, needLook: 84, board: BOARD, look: { queue: aula } }} />
  ),
};
export const Activity: Story = {
  render: () => <PageStory page={pages.Activity} props={{ ...shared, calls: calls(124), find: {} }} />,
};
/** From the page of a repository: a call with a wrong input is open. */
export const ActivityFailedOpen: Story = {
  render: () => {
    const all = calls(10);
    const failed = all.rows.filter(
      ({ ending, repository }) => ending !== "ok" && ending !== "empty" && repository === aula,
    );
    return (
      <PageStory
        page={pages.Activity}
        props={{ ...shared, calls: { ...all, rows: failed }, find: { repository: aula, show: "failed" as const } }}
      />
    );
  },
  play: async ({ canvasElement }) => {
    for (const row of within(canvasElement).getAllByText("Input and answer")) await userEvent.click(row);
  },
};
export const ActivityEmpty: Story = {
  render: () => <PageStory page={pages.Activity} props={{ ...shared, calls: calls(0), find: {} }} />,
};
export const Connect: Story = {
  render: () => <PageStory page={pages.Connect} props={{ ...shared, mcp: MCP, of }} />,
};
export const ConnectFilled: Story = {
  render: () => <PageStory page={pages.Connect} props={{ ...shared, mcp: MCP, of }} />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.type(page.getByLabelText("Folder"), "~/aula");
    await userEvent.type(page.getByLabelText("Your own words"), "Only the packages in crates/.");
    await userEvent.click(page.getByRole("button", { name: "Copy the prompt" }));
  },
};
export const ConnectWrong: Story = {
  render: () => <PageStory page={pages.Connect} props={{ email, repositories: [], mcp: MCP, of: {} }} />,
  play: async ({ canvasElement }) => {
    await userEvent.type(within(canvasElement).getByLabelText("Repository"), "https://github.com/acme/shop");
  },
};
export const Welcome: Story = {
  render: () => <PageStory page={pages.Welcome} props={{ signIn: "/login" }} />,
};
export const Authorize: Story = {
  render: () => (
    <PageStory
      page={pages.Authorize}
      props={{ client: "OpenCode", redirectHost: "127.0.0.1", local: true, handle: "" }}
    />
  ),
};
export const ErrorPage: Story = {
  render: () => <PageStory page={pages.Error} props={{ status: 404, message: "No report has this number." }} />,
};
