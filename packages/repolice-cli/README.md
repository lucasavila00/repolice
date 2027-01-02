# @beff/repolice-cli

The command `repolice` of this checkout. At the root of the repository:

```sh
pnpm repolice push --full-after-hours 24 <url>
```

It builds `crates/repolice-cli`, and then becomes this program, in the folder of the caller. In another repository, call it by its path: `<this checkout>/node_modules/.bin/repolice`.
