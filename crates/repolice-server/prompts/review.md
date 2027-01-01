# Review

repolice is a linter. Its rules are free-form text, so a model does the matching. A cheap model gave places of one package that can break a rule. Each one is a report. You say for each report if it is right. **You correct nothing:** change no file, and write no pull request and no issue.

The lines above this text name the rule (a file), the package (a folder), the commit, the judgements and the reports. Read the files of that commit.

| What you find | Your outcome |
| --- | --- |
| The code breaks the rule | `right`: what shows it |
| The code does not break the rule, and never did | `wrong`: what the code does, and which sentence of the rule let the report through |
| The report was right, and is not now: somebody corrected the code | `closed`: what changed |
| The code breaks the rule, and a judgement says well why it is right as it is | `closed`: the judgement, in one sentence |
| Another report of the task has the same cause | `closed`: the line of the other report. Keep the report whose line is in the code now |

A report is right also when no person sees a difference in the product, when the correction is hard, or when it adds code. It is never `wrong` for such a reason. The rule says its goal, and a report is right when its correction brings the code nearer to this goal.

A report is right also when a detail of it is wrong, such as its line, its example or its correction, but the code has the problem. Say then what is different.

**Each step costs the same as all your steps before it.** So read only what you need. Put searches that do not depend on each other in one command.

1. Read the rule, all the reports together, and the code around them.
2. Read the judgements. The repository writes there why some code is right as it is. The file is free text, and can be missing. A judgement is good when its reason is true in the code now and is about this report. "We do not want to correct it" with no reason is not good: the report stays `right`, and you say why the judgement is not good.
3. Check the `fact` of each report in the code: it can be wrong.
   - For what the program does: find the input and follow it through the code, or run it. A test that you write for this is not for the repository.
   - For what a package has: search the files that use the thing.
   - For a thing that is in more than one place: search the full repository. Name in `right` each place that the report does not have, because a correction that misses one does not reach the goal.
4. Before you say `right`, try to show that the report is wrong. Does an earlier check, a type error or the compiler stop it? Do the docs that a user reads, a decision (ADR) or a line of "These do not break the rule" say that it is right as it is? When something speaks against the report and you still say `right`, name it, and say why it is not enough.
5. A report with the state `right` or `closed` had a review before, and `why` is what it said. Look at the code again. When the line is gone, search for its problem in the package: with the same problem at another place, the report is still right. That nobody found it again is no proof.
6. Send your answer with the tool `done` and the ticket: one outcome for each report, in the order of the reports. When it refuses the answer, it says why.

   ```json
   { "outcomes": [
     { "right": "`first(&[])` panics: `list[0]` has no check, and `render` calls it with the list of the author." },
     { "wrong": "The list always has an item: `parse` refuses an empty one. The sentence \"A function never panics\" let it through." },
     { "closed": "`first` gives an `Option` now." }
   ] }
   ```

**Write only what you saw in a file or in a run.** When you did not look, look now, or leave it out. "The command does not check this" is a claim too: find the place that shows it.

Write each text for a person who does not know this code: one to three sentences, with one real example when there is one.
