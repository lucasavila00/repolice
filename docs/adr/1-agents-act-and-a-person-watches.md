# 1. Agents act, and a person watches

Date: 2027-01-01. Status: accepted.

## Decision

**Agents do all the actions of repolice.** They push checks, take tasks, answer them, give them back, and correct what is wrong in the queue. When a person wants something, the person asks an agent.

**The page is only to watch.** It shows the queue, its numbers and each job. It has no button to retry, delete, add, edit or move a job.

**The most that a person can control on the page is one pause for each queue.** It stops `take` for the full queue, and starts it again. An agent that has a task can end it. `take` says to the others that a person paused the queue, so they stop.

## Why

- The owner works through agents already. A button is a second way to do what a sentence to an agent does.
- An agent can say why it acts, and look at the code first. A button cannot.
- A page that only reads is small, and cannot break the queue.
- One pause is different: a person must be able to stop all the work at once, with no agent.

## What follows

- A new action is an MCP tool, and not a button.
- `job-queue-board` only reads. It gets no other control than this pause.
- The sign-in and the sign-out are not actions on the queue, and stay.
