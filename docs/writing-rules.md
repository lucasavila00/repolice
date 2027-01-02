# Write a rule

A rule is a goal of your repository, in a file next to its code: `repolice/rules/<name>.md`. Agents that know nothing of your conversations read it, and only it. What is not in the file does not exist for them.

## Why agents give weak answers

| What you ask | What an agent does | What to ask |
| --- | --- | --- |
| "Make this package perfect" | It says that the package is good, and finds nothing | Questions about the package, and its weakest thing |
| "Find what breaks these sentences" | It searches for some words, does not read the package, and says "nothing found" | A summary and an opinion first. An agent that must explain a thing and judge it cannot skip reading it |
| A rule with no goal | It uses its own measure: "does a user meet a bug?". It then calls the rest trivial | The goal, and what real work is |
| "Is this right?" | It agrees | A fact that another agent can check |

It is the same idea as 100% test coverage. The number is not the goal. But nobody can reach it and keep dead code.

repolice always asks for the summary and the opinion, and refuses an answer with none. Your rule says what they must be about.

## The parts of a rule

1. **The goal.** What do you get when no code breaks the rule? Write it in the words of the owner, with the reason. The agents decide with it what real work is.
2. **The questions.** What must an agent explain about the package before it searches? A good question has an answer that is a list from the code. It has no good answer when the code is wrong. Say also which answer is weak: "package X needs it".
3. **What breaks the rule**, each one with **the fact** that shows it. Another agent must be able to check the fact in one minute: an input and its result, a path, a quote, a search. Ask there for no correction and no cause: a model that finds problems well proposes weak corrections. What you know about a good correction goes in its own part of the rule, for the one who corrects the code.
4. **What does not break the rule.**
5. **One example**, from your code, with its correction.
6. **Where it is true**: which code the rule is for, and which line is the place of a report.

[The rules of aula](https://github.com/lucasavila00/aula/tree/main/repolice/rules) have these parts.

## Before you change a rule

- **Does the goal stay whole?** Each line of "does not break the rule" makes the rule smaller. Add one only for a report that is wrong, and never because a right report is small, old or much work. When a right report must stay as it is, write a judgement in the package.
- **Do not add what the owner did not say**, such as a limit of size, or an exception for code that "only looks the same".
- **Keep the questions.** When a rule gives wrong reports, correct the sentence that let them through. Do not delete what makes the agent think.
- **Few reports are not a bad sign.** After the code is corrected, a good rule keeps it good. Read the summaries and the opinions of the tasks with no report, to see if the agents did the work.
- **When the owner says a goal again, it was lost.** Write it in the rule, and not in your memory or only in an issue.

After a change of a rule, each package needs a new look from the next `repolice push`.
