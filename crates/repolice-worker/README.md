# repolice-worker

<!-- cargo-rdme start -->

## What it is

The harness behind `repolice work`: a model of a provider, a shell that only reads, and the MCP server of repolice. It starts an agent
for each task that waits. An agent is one new conversation, and its model itself calls the tools `take`, `done` and `fail` of the
server, as each other AI does.

## What it refuses

- **To know what the work is.** The first message and the server say it. The harness passes the calls on, and changes nothing in them.
- **To read a text to decide something.** The tool `waiting` of the server says how many tasks there are, and an agent ends when it
  calls no more tools. What the model says is only in the file of its session.
- **To count exactly.** It can start more agents than there are tasks. An agent that gets no task ends after one or two steps.
- **A real shell.** The commands are the real programs of [wasi-programs](https://github.com/lucasavila00/wasi-programs) in a sandbox,
  over the files of git in memory
  ([ADR 4](https://github.com/lucasavila00/repolice/blob/main/docs/adr/4-the-shell-of-the-worker.md)). No command can change a file or
  use the network.
- **To give a task back.** After Ctrl-C or an error, the lock of the server ends after two hours.

## What it exports

| Export | What it does |
| --- | --- |
| `login` | It signs in to the server with the browser, and keeps the sign-in in `~/.config/repolice/worker.json` |
| `Work`, `work` | It starts agents for the tasks of one kind in a repository of GitHub |

`work` writes one line of JSON for each agent: how it ended, its steps, tokens, dollars and seconds. It starts no more after an error
of the API about the key, the credit or a limit (401, 402, 403, 429), and after three agents in a row that ended with an error.

It needs `git`. Each session is a file in `~/.local/share/repolice/sessions`, with one line of JSON for each message. The clones, and
what wasmtime compiled, are in `~/.cache/repolice`. The first start compiles the programs of the shell.

## Build it

The build downloads the release of wasi-programs that `build.rs` names, and the library has it inside. With the archive at a path in
the variable `WASI_PROGRAMS`, the build needs no network.

<!-- cargo-rdme end -->
