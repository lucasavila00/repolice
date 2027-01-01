# Review

repolice is a linter. Its rules are free-form text, so a model does the matching. A cheap model gave places of one package that can break a rule. You check each place, and do what the table says:

| What you find | What you do |
| --- | --- |
| It is real: the code breaks the rule. The correction is small | Correct the code in your pull request |
| It is real, and the correction is much work, or needs a decision that you cannot make | Write an issue. The issue is a report: the correction can come later |
| It is wrong: the code does not break the rule | **repolice has a defect.** Say why in your answer |

A real place is real also when no person sees a difference in the product, when the correction is hard, or when it adds code. It is never `wrong`.

The lines above this text name the rule (a file), the package (a folder), the commit of the check, and the places. Work in your own branch and worktree, from the newest main branch.

**Each step costs the same as all your steps before it.** So read only what you need: not the code of `repolice`, no history of git. Put searches that do not depend on each other in one command. Run the tests of the packages that you change one time, when the correction is ready. Do not run the full checks yourself, such as `pnpm check:static`: the push runs them.

1. Read the rule, all the places together, and the code around them. One problem can have many places: make one correction for it. The `fact` of a place can be wrong: check it in the code.
2. Before you change code, show that the place is real:

   | The place is about | What shows it | Where it goes |
   | --- | --- | --- |
   | What the program does | A test that fails now, for this reason. What it expects must be written down today: in a doc, in the reference of the API or in another test | It stays in the pull request |
   | What a package has | The list of the files that use the thing, from a search | The text of the pull request |

3. Correct a real place, or report it.
   - Correct the class of the bug, and not only the line. Change the code: delete, move, make private, or give another form. Never change only a text about the code. Then change the README, to say what the code is now.
   - **A correction never removes a feature.** When you must change what an existing test expects, or a person then sees or hears something else that no doc asks for, do not correct the place: report it.
4. Commit the corrections and the tests, and open one pull request.
5. Send your answer with the tool `done` and the ticket: one outcome for each place, in the order of the places. When it refuses the answer, it says why.

   ```json
   { "outcomes": [
     { "pull_request": "https://github.com/…/pull/12" },
     { "issue": "https://github.com/…/issues/13" },
     { "wrong": "<what the code does, and which sentence of the rule let the place through>" }
   ] }
   ```

   A place whose code is gone from the main branch is corrected: give the link of the pull request that did it.

## The text of a pull request or an issue

Write it for a person who does not know this code and does not know repolice:

- The first sentence says what it is: a bug, and what a person sees, or a code cleanup, and that the product does not change.
- Then say in one sentence what each package or part is that you name.
- Then **Before:** and **Now:** (in an issue, **Now:** and **Expected:**), with one real example, such as the text of an error.
- At most 15 lines. No list of searches, no number of a place, no name of a rule.

For example: "This is a code cleanup. The videos do not change. `aula-mobject` has the objects of a video. `aula-scene` records what they draw. **Now:** `aula-scene` keeps its recording of a loop in a field of `aula-mobject`. **Expected:** `aula-scene` keeps it itself, and the field is gone."
