import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { JsonTree } from "../src/board/json-tree.tsx";
import { about, long } from "../src/board/texts.ts";

test("a time has at most two units", () => {
  const texts = [0.04, 9.96, 59.6, 185, 3600, 7800, 273_600].map(long);
  expect(texts).toEqual(["0.0 s", "10 s", "1 min", "3 min 5 s", "1 h", "2 h 10 min", "3 d 4 h"]);
  expect([5, 2916, 7800].map(about)).toEqual(["1 min", "49 min", "2 h 10 min"]);
});

test("in a tree, a text is never HTML, and only a web address is a link", () => {
  const value = { "<b>": ["<i>", "javascript:alert(1)", 'https://a.test/?b="c'], n: null, e: {} };
  const page = renderToStaticMarkup(<JsonTree value={value} />);
  expect(page).not.toMatch(/<b>|<i>/);
  expect(page.match(/href=/g)).toHaveLength(1);
  expect(page).toContain('href="https://a.test/?b=&quot;c"');
});
