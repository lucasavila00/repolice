# repolice-cli

<!-- cargo-rdme start -->

## What it is

The program `repolice`. It finds the checks of the repository of the current folder, and sends them to the queue of
`repolice-server`.

## What it refuses

- **The tasks.** An AI takes them and answers them through MCP.
- **A sign-in.** The MCP tool `push` of the server gives a URL that works for five minutes.

## What it exports

It is a program, so it exports no Rust.

| Command | What it does |
| --- | --- |
| `repolice lint` | It says what in `repolice.json` wastes work, such as a package that is too small for a task of its own. It sends nothing. With a warning, it fails |
| `repolice push --full-after-hours <hours> [--skip-test-changes=<true\|false>] <url>` | It sends each rule and package of the last commit, with their hashes of git, and prints how many need a new look. A package that did not change for these hours gets a full look after the look at its changes. The number has no default, because each full look costs money. A change of only tests needs no new look, but with `--skip-test-changes=false` it does |

It refuses a rule or a package with changes that are not in a commit, and a commit that no remote has.

<!-- cargo-rdme end -->
