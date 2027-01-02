// The prompts for an AI that uses repolice. They say what an AI does not do by itself: one new subagent for each task, and
// when to stop (`AGENTS.md`, "How to prompt another AI").

export type Work = "push" | "suspect" | "hint" | "review" | "decide" | "reports";

export const WORKS: readonly { readonly work: Work; readonly name: string; readonly about: string }[] = [
  { work: "push", name: "1. Add the checks", about: "Sends each rule and package. Those that changed need a look." },
  {
    work: "suspect",
    name: "2. Find",
    about: "Finds the places that can break a rule. The model must be in the list of the server.",
  },
  {
    work: "hint",
    name: "Give hints",
    about: "Finds more places, with the models that the server has for hints. The reviews check them.",
  },
  {
    work: "review",
    name: "3. Review",
    about:
      "Says which reports are right. Two different models of the list of the server must do it: use it with each one.",
  },
  {
    work: "decide",
    name: "4. Decide",
    about: "Ends what the two reviews do not agree on. The model must be in the list of the server.",
  },
  { work: "reports", name: "5. Read the result", about: "Shows you the checked reports." },
];

export interface Values {
  readonly repository: string;
  readonly folder: string;
  readonly most: string;
}

export const FIELDS = ["repository", "folder", "most"] as const satisfies readonly (keyof Values)[];

type Field = (typeof FIELDS)[number];

/** A part of a prompt: a text, or the place of a value. */
export type Part = string | { readonly field: Field };

const at = (field: Field): Part => ({ field });

function tasks(kind: "suspect" | "hint" | "review" | "decide"): readonly Part[] {
  return [
    "First bring ",
    at("folder"),
    " to the newest commit of the main branch. If it has changes with no commit, stop and tell me.\n\n",
    `Then do the ${kind} tasks of repolice for `,
    at("repository"),
    ` until a subagent answers NO ${kind} TASK. `,
    "Do each task in its own new subagent, at most ",
    at("most"),
    " at the same time.\n\n",
    `The subagent itself calls take of the MCP server repolice one time (it can give a few small tasks together, kind ${kind}, and as model the exact name of the model that the subagent runs on, with its version, and not yours), reads the code in `,
    at("folder"),
    ", changes no file, calls done for each task, runs the command that it gives, and only then answers you with the line that done or take gives for it. Only that line says what is left: show me the last one at the end. When take refuses, try no other model name: stop, and tell me what it says.\n\n",
    `You take no task and read no code. Do no tasks of another kind. Commit nothing and open no pull request: the result is in the queue.`,
  ];
}

export const PROMPTS: Readonly<Record<Work, readonly Part[]>> = {
  push: [
    "Add the checks of ",
    at("repository"),
    " to repolice. In ",
    at("folder"),
    ", go to the newest commit of the main branch. If it has changes with no commit, stop and tell me. ",
    "Then call push of the MCP server repolice, run the command that it gives, and tell me what it says. Do no task.",
  ],
  suspect: tasks("suspect"),
  hint: tasks("hint"),
  review: tasks("review"),
  decide: tasks("decide"),
  reports: [
    "Call reports of the MCP server repolice for ",
    at("repository"),
    " with no package, and show me a table with the number of checked reports for each package. Then call it for the three packages with the most reports, one package at a time and all its parts, and show me the five most important ones, each with its number, its file and what is wrong. Change nothing.",
  ],
};

export const uses = (work: Work, field: Field): boolean =>
  PROMPTS[work].some((part) => typeof part !== "string" && part.field === field);

const PROBLEMS: Readonly<Record<Field, (value: string) => string | null | undefined>> = {
  repository: (value) => {
    if (value === "") return "Write the repository.";
    return /^[\w.-]+\/[\w.-]+$/.test(value) ? null : "Write it as owner/name.";
  },
  folder: (value) => (value === "" ? "Write the folder of your checkout." : null),
  most: (value) => (/^[1-9]\d?$/.test(value) ? null : "Write a number from 1 to 99."),
};

/** What is wrong with a value. Null: it is good. */
export const problem = (field: Field, value: string): string | null | undefined => PROBLEMS[field](value.trim());

/** The text of the prompt. Call it only when no value has a problem. */
export function promptText(work: Work, values: Values, more: string): string {
  const text = PROMPTS[work].map((part) => (typeof part === "string" ? part : values[part.field].trim())).join("");
  return more.trim() === "" ? text : `${text}\n\n${more.trim()}`;
}
