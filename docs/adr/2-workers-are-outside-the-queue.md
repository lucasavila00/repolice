# 2. Workers are outside the queue

Date: 2027-01-01. Status: accepted.

## Decision

**A worker is never a part of repolice.** repolice has the tasks. What does a task is another program, which takes it with `take` and answers it with `done`.

This is true for each worker: an agent such as Claude Code or OpenCode, and also a small program of ours that calls a model with no agent ([#5](https://github.com/lucasavila00/repolice/issues/5)). Such a program runs in its own container, with its own configuration. It uses the same public interface as each other worker, and has no access to the database.

It is true also for what adds the tasks. `repolice push` finds the checks of a checkout, and later a program of ours does it each minute ([#11](https://github.com/lucasavila00/repolice/issues/11)). That program is not the server: it has its own container and its own access to the repositories, and sends the checks through the public interface.

## Why

- The queue stays small, and works with any worker.
- A worker can stop, change or be slow, and the queue does not.
- The key of a model and its cost stay in the worker.

## What follows

- The server calls no model, and starts no worker.
- The server does not read git, and has no access to a repository.
- The server does not know which kind of worker took a task. It only saves its name.
