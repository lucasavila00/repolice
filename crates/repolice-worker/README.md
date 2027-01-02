# repolice-worker

<!-- cargo-rdme start -->

## What it is

The program `repolice-worker`. It is a small harness: a model of a provider, a shell that only reads, and the MCP server of repolice.
The model itself calls the tools `take`, `done` and `fail` of the server, as each other AI does.

## What it refuses

- **To know what the work is.** The first message and the server say it. The program passes the calls on, and changes nothing in them.
- **A real shell.** The commands are the real programs in a sandbox, over the files of git in memory
  ([ADR 4](https://github.com/lucasavila00/repolice/blob/main/docs/adr/4-the-shell-of-the-worker.md)). No command can change a file or
  use the network.
- **To give a task back.** After Ctrl-C or an error, the lock of the server ends after two hours.

## What it exports

It is a program, so it exports no Rust.

| Command | What it does |
| --- | --- |
| `repolice-worker login` | It signs in to the server with the browser, and keeps the sign-in in `~/.config/repolice/worker.json` |
| `repolice-worker run <owner>/<name> --model <model> --kind <kind>` | It runs one conversation about this repository of GitHub |

The options of `run`:

| Option | What it is | With no option |
| --- | --- | --- |
| `--times <number>` | How many conversations. It stops before when one ends with a line that starts with `NO` or `REFUSED` | 1 |
| `--at-once <number>` | How many of them at the same time | 1 |
| `--message <text>` | The first message, in place of the one that uses `--kind` | `src/first-message.md` |
| `--api <url>` | The chat API of the provider | Vercel AI Gateway |
| `--key <file>` | The file with the key of the API | `~/.config/repolice/vercel-key` |
| `--programs <folder>` | The programs of the shell, from [wasi-programs](https://github.com/lucasavila00/wasi-programs) | `~/.local/share/repolice/programs` |
| `--server <url>` | The MCP server, also for `login` | `https://repolice.lucasavila.com/mcp` |

The clones and the sessions are in `~/.local/share/repolice`. A session has one line of JSON for each message.

<!-- cargo-rdme end -->
