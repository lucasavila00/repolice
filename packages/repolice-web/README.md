# repolice-web

The pages of repolice that a person sees. The server gives the data of each page, and React draws it in the browser.

## Where the tools come from

It has no tools of its own. They come from [aula](https://github.com/lucasavila00/aula), as git dependencies at one commit:

| What                                                           | From                                                   |
| -------------------------------------------------------------- | ------------------------------------------------------ |
| Inertia: typed pages, links and actions                        | `aula-inertia`, here and in `crates/repolice-server`   |
| The React Compiler, Tailwind, the colours and the error screen | `aula-ui`                                              |
| Buttons, tables, tabs and charts                               | [Kumo](https://github.com/cloudflare/kumo), as in aula |

To take a newer aula, write the same commit in `package.json` here and in `crates/repolice-server/Cargo.toml`. Then look at the two `aula-` packages in the `pnpm-lock.yaml` of the root: the `resolution` of each must have `path: /packages/<name>`. pnpm 10 forgets it at each `pnpm add` and each new commit, and an install on a clean computer then fails. Write it by hand. A test says when it is gone.

When something in aula stops us, open a pull request there, and do not copy its code.

## The files

| File                             | What it has                                                                                                 |
| -------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `src/board/`                     | The page of a queue and of a job. It knows nothing of repolice, and `crates/job-queue-board` makes its data |
| `src/reports/`                   | The pages of the reports: the overview, the list and one report                                             |
| `src/activity/`                  | The page of the activity: the calls of the AIs, and what they got                                           |
| `src/pages.tsx`, `src/shell.tsx` | The pages of repolice, and the bar above them                                                               |
| `src/contract.ts`                | The types of the data. `./contract.sh` writes it from `crates/repolice-server/src/pages.rs`. Do not edit it |
| `src/main.tsx`                   | The start in the browser                                                                                    |
| `vite.config.ts`                 | The build: `dist/` has the files and the two HTML documents of the server                                   |

`pnpm storybook` shows each page with example data, and with no server. Look there at each change of a page, in light, dark and on a phone. The lint has the rules of aula: `lint/plugin.ts` is a copy of its plugin. `pnpm run check` runs all checks, and `pnpm build` makes `dist/`. To see the pages, run `docker compose up --build` at the root of the repository.

## Rules

They are those of aula: no React effect, no React context and no `useMemo`. Use a component of Kumo when Kumo has it. A page is only to watch: [ADR 1](../../docs/adr/1-agents-act-and-a-person-watches.md).
