# The files of this task

Other agents work in this checkout now, and it can be at another commit. So first make a folder for this task alone, with the files of its commit. Run these lines in the checkout:

```sh
find /tmp/repolice -mindepth 1 -maxdepth 1 -mmin +180 -exec rm -rf '{{}}' +
git worktree prune
git cat-file -e {commit} || git fetch origin {commit}
git worktree add --detach {folder} {commit}
```

The first two lines remove the folders that tasks left more than three hours ago: an AI has a task for two hours at most. The first one can say that there is no `/tmp/repolice`: this is no problem.

**Read, search and run git only in `{folder}`.** Use the full path, or start each command with `cd {folder} &&`. A file of the checkout can be older or newer, and an answer about it is wrong. Change nothing in the checkout.

When you cannot make the folder, do not read other files: call `fail` with the error of git. At the end, `done` and `fail` give the command that removes the folder.

