import { readFileSync } from "node:fs";

import { expect, test } from "vitest";

import { WORKS, problem, promptText } from "../src/prompt/prompt.ts";

test("a prompt has each value, and says how to work", () => {
  const values = { repository: " acme/shop ", folder: "~/shop", most: "4" };
  const text = promptText("suspect", values, " Only crates/. ");
  expect(text).toContain("the suspect tasks of repolice for acme/shop until a subagent answers NO suspect TASK");
  expect(text).toContain("its own new subagent, at most 4 at the same time");
  expect(text).toContain("the exact name of the model that the subagent runs on");
  expect(text.endsWith("\n\nOnly crates/.")).toBe(true);
  for (const { work } of WORKS) expect(promptText(work, values, "")).not.toMatch(/undefined|\[object/);
});

test("a value with a wrong form has a reason", () => {
  expect(problem("repository", "https://github.com/acme/shop")).toBe("Write it as owner/name.");
  expect([problem("repository", "acme/shop"), problem("most", "0"), problem("folder", " ")]).toEqual([
    null,
    "Write a number from 1 to 99.",
    "Write the folder of your checkout.",
  ]);
});

// pnpm 10 forgets this line, and then an install on a clean computer fails.
test("the lockfile has the folder of each package of aula", () => {
  const lock = readFileSync(new URL("../../../pnpm-lock.yaml", import.meta.url), "utf8");
  for (const name of ["aula-inertia", "aula-ui"]) expect(lock).toContain(`path: /packages/${name}, tarball:`);
});
