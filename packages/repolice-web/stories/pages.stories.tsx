import type { Meta, StoryObj } from "@storybook/react-vite";
import { userEvent, within } from "storybook/test";

import { pages } from "../src/pages.tsx";
import { BOARD, REPORTS, list, sums, unreviewed } from "./data.ts";
import { PageStory } from "./page-story.tsx";

const meta = { title: "Pages" } satisfies Meta;

export default meta;

type Story = StoryObj<typeof meta>;

const email = "ana@example.com";
const MCP = "https://repolice.example.com/mcp";
const open = ["right", "initial"] as const;

export const Overview: Story = {
  render: () => <PageStory page={pages.Overview} props={{ email, sums: sums(REPORTS), of: {} }} />,
};
/** The suspect tasks run, and no review did anything. */
export const OverviewWithNoReview: Story = {
  render: () => (
    <PageStory page={pages.Overview} props={{ email, sums: sums(unreviewed(REPORTS.slice(0, 9))), of: {} }} />
  ),
};
export const OverviewEmpty: Story = {
  render: () => <PageStory page={pages.Overview} props={{ email, sums: [], of: {} }} />,
};
export const Reports: Story = {
  render: () => <PageStory page={pages.Reports} props={{ email, list: list(REPORTS, open), find: {} }} />,
};
/** From a cell of the heatmap. */
export const ReportsOfOneSentence: Story = {
  render: () => {
    const [sum] = sums(REPORTS);
    const find = { package: sum?.package ?? null, rule: sum?.rule ?? null, sentence: sum?.sentence ?? null };
    const rows = REPORTS.filter((report) => report.package === find.package && report.rule === find.rule);
    return (
      <PageStory
        page={pages.Reports}
        props={{ email, list: { ...list(REPORTS, open), rows: rows.slice(0, 1) }, find }}
      />
    );
  },
};
export const ReportsEmpty: Story = {
  render: () => <PageStory page={pages.Reports} props={{ email, list: list([], open), find: {} }} />,
};
const report = (verdict: string): Story => ({
  render: () => {
    const found = REPORTS.find((one) => one.verdict === verdict);
    return found == null ? <p>No such report.</p> : <PageStory page={pages.Report} props={{ email, report: found }} />;
  },
});
export const ReportChecked: Story = report("right");
export const ReportNotReviewed: Story = report("initial");
export const ReportWrong: Story = report("wrong");
export const Queue: Story = {
  render: () => <PageStory page={pages.Queue} props={{ email, board: BOARD, look: {} }} />,
};
export const Connect: Story = {
  render: () => <PageStory page={pages.Connect} props={{ email, mcp: MCP, repositories: ["lucasavila00/aula"] }} />,
};
export const ConnectFilled: Story = {
  render: () => <PageStory page={pages.Connect} props={{ email, mcp: MCP, repositories: ["lucasavila00/aula"] }} />,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.type(page.getByLabelText("Folder"), "~/aula");
    await userEvent.type(page.getByLabelText("Your own words"), "Only the packages in crates/.");
    await userEvent.click(page.getByRole("button", { name: "Copy the prompt" }));
  },
};
export const ConnectWrong: Story = {
  render: () => <PageStory page={pages.Connect} props={{ email, mcp: MCP, repositories: [] }} />,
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
