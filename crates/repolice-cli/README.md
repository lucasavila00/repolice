# repolice-cli

<!-- cargo-rdme start -->

## What it is

The program `repolice`. It finds the checks of the repository of the current folder, and sends them to the queue of
`repolice-server`. It can also do the tasks of a queue with a model, when no other AI does them.

## What it refuses

- **To know the tasks.** An AI takes them and answers them through MCP. `repolice work` is the harness of such an AI
  ([`repolice-worker`](../repolice-worker/README.md)).
- **A sign-in for `push`.** The MCP tool `push` of the server gives a URL that works for five minutes.

## What it exports

It is a program, so it exports no Rust.

| Command | What it does |
| --- | --- |
| `repolice lint` | It says what in `repolice.json` wastes work, such as a package that is too small for a task of its own. It sends nothing. With a warning, it fails |
| `repolice push --full-after-hours <hours> [--skip-test-changes=<true\|false>] <url>` | It sends each rule and package of the last commit, with their hashes of git, and prints how many need a new look. A package that did not change for these hours gets a full look after the look at its changes. The number has no default, because each full look costs money. A change of only tests needs no new look, but with `--skip-test-changes=false` it does |
| `repolice login` | It signs in to the server with the browser, for `repolice work` |
| `repolice work <owner>/<name> --kind <kind> --model <model>` | It starts an agent with this model for each task of this kind that waits |

| Option of `work` | What it is | With no option |
| --- | --- | --- |
| `--tasks <number>` | The most agents | 1 |
| `--at-once <number>` | The most agents at the same time | 1 |
| `--message <text>` | The first message of each agent | It says to take one time, and to do what it gets |
| `--api <url>` | The chat API of the provider | Vercel AI Gateway |
| `--key <file>` | The file with the key of the API | `~/.config/repolice/vercel-key` |
| `--server <url>` | The MCP server, also for `login` | `https://repolice.lucasavila.com/mcp` |

`push` refuses a rule or a package with changes that are not in a commit, and a commit that no remote has.

<!-- cargo-rdme end -->
