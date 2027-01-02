#!/usr/bin/env node
// The `repolice` command of this checkout (`pnpm repolice`): it builds the program of crates/repolice-cli, and becomes it.
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../..", import.meta.url));
// The build runs at the root, which has the version of Rust. The program runs in the folder of the caller.
const build = ["build", "--quiet", "--release", "--locked", "--package", "repolice-cli", "--target-dir", "target"];
const { status, error } = spawnSync("cargo", build, { cwd: root, stdio: "inherit" });
if (error != null) throw error;
if (status !== 0) process.exit(status ?? 1);

const program = `${root}target/release/repolice`;
// The program takes the place of this process: its stdio, its signals and its exit code are those of the command.
process.execve?.(program, [program, ...process.argv.slice(2)]);
