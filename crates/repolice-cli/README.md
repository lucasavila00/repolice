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
| `repolice push <url>` | It sends each rule and package of the last commit, with their hashes of git, and prints how many are new |

It refuses a rule or a package with changes that are not in a commit, and a commit that no remote has.

<!-- cargo-rdme end -->
