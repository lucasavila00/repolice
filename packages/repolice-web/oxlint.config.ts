// The lint (`pnpm lint`): the rules of aula for its web app, with type-aware rules, the local rules of lint/plugin.ts and the
// rule sets of the React plugins. lint/plugin.ts is a copy of packages/dev-scripts/lint-plugin.ts of aula.

// No types: oxlint reads this file, and `tsc` does not.
import jsxA11y from "eslint-plugin-jsx-a11y";
import react from "eslint-plugin-react";
import reactHooks from "eslint-plugin-react-hooks";
import { defineConfig } from "oxlint";

/** The JS plugins of the React rules, by their names here. */
const REACT_PLUGINS = [
  { name: "react-js", specifier: "eslint-plugin-react" },
  { name: "react-hooks-js", specifier: "eslint-plugin-react-hooks" },
  { name: "jsx-a11y-js", specifier: "eslint-plugin-jsx-a11y" },
];

/** A rule setting of an ESLint config: a level, or a level and its options. */
type Setting = number | string | readonly unknown[];

/** The rules `rules` of the plugin `from`, by the name `to` of its JS plugin here: a rule that is
 * on is an error, with its options. */
function errors(rules: Readonly<Record<string, Setting>> | undefined, from: string, to: string) {
  if (rules === undefined) throw new Error(`the plugin ${from} has no such rule set`);
  return Object.fromEntries(
    Object.entries(rules).map(([name, setting]) => {
      const [level, ...options] = Array.isArray(setting) ? setting : [setting];
      const on = level !== 0 && level !== "off";
      return [`${to}/${name.slice(from.length + 1)}`, on ? ["error", ...options] : "off"];
    }),
  );
}

/** JSON is parsed only by `parseJson` (`aula-contract/src/either.ts`): a text from another program
 * is data in an `Either`. Tests, tooling and build scripts parse their own JSON in Node. */
const NO_JSON_PARSE = {
  object: "JSON",
  property: "parse",
  message: "Parse JSON with a parser of Beff.",
};

/** No React effects (#1554): they run late, run twice and depend on the order of renders. The work
 * goes in an event handler, or in the shell after the state changes. The DOM work that React
 * cannot do with props (a native dialog, the scroll of a box) is two hooks in one file,
 * a file of its own, the one file whose override allows them. An override
 * that sets `no-restricted-imports` or `no-restricted-properties` replaces the base setting, so
 * each one carries these too. */
const NO_REACT_EFFECTS_MESSAGE =
  "No React effects (#1554): do the work in an event handler or in the shell after the state changes. Do not give a ref callback a dependency list.";
const NO_REACT_EFFECTS = {
  name: "react",
  importNames: ["useEffect", "useLayoutEffect", "useInsertionEffect"],
  message: NO_REACT_EFFECTS_MESSAGE,
};
const NO_REACT_EFFECT_PROPERTIES = ["useEffect", "useLayoutEffect", "useInsertionEffect"].map((property) => ({
  object: "React",
  property,
  message: NO_REACT_EFFECTS_MESSAGE,
}));

/** No React context of aula: a component gets the DIY capabilities that it uses as a `capabilities`
 * prop, so its signature names them. `use` stays: it reads a promise. It goes beside each setting
 * of the React effects rule. */
const NO_REACT_CONTEXT_MESSAGE =
  "No React context: give the component a `capabilities` prop with the DIY capabilities that it uses.";
const NO_REACT_CONTEXT = {
  name: "react",
  importNames: ["createContext", "useContext"],
  message: NO_REACT_CONTEXT_MESSAGE,
};
const NO_REACT_CONTEXT_PROPERTIES = ["createContext", "useContext"].map((property) => ({
  object: "React",
  property,
  message: NO_REACT_CONTEXT_MESSAGE,
}));

/** Mocks are forbidden (AGENTS.md): the properties of `vi` that mock. */
const NO_MOCK_PROPERTIES = [
  "mock",
  "doMock",
  "doUnmock",
  "unmock",
  "hoisted",
  "spyOn",
  "stubGlobal",
  "stubEnv",
  "useFakeTimers",
  "importMock",
  "importActual",
  "fn",
  "mocked",
].map((property) => ({
  object: "vi",
  property,
  message: "Mocks are forbidden: pass a plain fake DIY capability (AGENTS.md).",
}));

/** No manual memoization in React code: the React Compiler compiles it (ADR 35) and memoizes it.
 * `useRef` stays: it holds DOM elements. */
const NO_MANUAL_MEMO_MESSAGE = "No manual memoization in React code: the React Compiler memoizes it (ADR 35).";
const NO_MANUAL_MEMO = {
  name: "react",
  importNames: ["useCallback", "useMemo", "memo"],
  message: NO_MANUAL_MEMO_MESSAGE,
};
const NO_MANUAL_MEMO_PROPERTIES = ["useCallback", "useMemo", "memo"].map((property) => ({
  object: "React",
  property,
  message: NO_MANUAL_MEMO_MESSAGE,
}));

/** The React profile of aula (its ADR 35). */
const REACT = {
  files: ["**/*.ts", "**/*.tsx"],
  rules: {
    ...errors(react.configs.flat.recommended.rules, "react", "react-js"),
    ...errors(react.configs.flat["jsx-runtime"].rules, "react", "react-js"),
    // `Head` of @inertiajs/react knows a tag by its `head-key`.
    "react-js/no-unknown-property": ["error", { ignore: ["head-key"] }],
    ...errors(reactHooks.configs["recommended-latest"].rules, "react-hooks", "react-hooks-js"),
    ...errors(jsxA11y.flatConfigs.recommended.rules, "jsx-a11y", "jsx-a11y-js"),
    "aula/heading-has-level": "error",
    "no-restricted-imports": ["error", { paths: [NO_REACT_EFFECTS, NO_REACT_CONTEXT, NO_MANUAL_MEMO] }],
    "no-restricted-properties": [
      "error",
      ...NO_MOCK_PROPERTIES,
      ...NO_REACT_EFFECT_PROPERTIES,
      ...NO_REACT_CONTEXT_PROPERTIES,
      ...NO_MANUAL_MEMO_PROPERTIES,
      NO_JSON_PARSE,
    ],
  },
};

/** Only a button, a link or an item of a menu has `onClick`: a browser cannot open a
 * row or a box with a click listener in a new tab. The elements of the DOM are a list of those that have no action of their
 * own, because the rule has no list of the others. */
const NO_CLICK_MESSAGE = "Only a button, a link or a menu item has onClick.";
const CLICKS = {
  files: ["src/**/*.tsx"],
  rules: {
    "react-js/forbid-component-props": [
      "error",
      {
        forbid: [
          {
            propName: "onClick",
            allowedForPatterns: ["*Button", "*Link", "*.Item", "*.Action"],
            message: NO_CLICK_MESSAGE,
          },
        ],
      },
    ],
    "react-js/forbid-dom-props": [
      "error",
      {
        forbid: [
          {
            propName: "onClick",
            disallowedFor: [
              ...["table", "thead", "tbody", "tfoot", "tr", "td", "th", "ol", "ul", "li", "dl", "dt", "dd"],
              ...[
                "div",
                "span",
                "p",
                "h1",
                "h2",
                "h3",
                "h4",
                "h5",
                "h6",
                "strong",
                "em",
                "code",
                "pre",
                "time",
                "mark",
              ],
              ...["main", "section", "article", "aside", "header", "footer", "nav", "figure", "img", "svg", "video"],
            ],
            message: NO_CLICK_MESSAGE,
          },
        ],
      },
    ],
  },
} as const;

export default defineConfig({
  plugins: ["typescript", "unicorn", "oxc", "import", "vitest"],
  jsPlugins: ["./lint/plugin.ts", ...REACT_PLUGINS],
  categories: {
    correctness: "error",
    suspicious: "error",
  },
  rules: {
    "typescript/no-explicit-any": "error",
    // Off (#1466): the nullish rules require `x?: T | null | undefined`, whose explicit
    // `undefined` on an optional parameter this rule calls a duplicate constituent.
    "typescript/no-duplicate-type-constituents": "off",
    "typescript/ban-ts-comment": [
      "error",
      {
        "ts-ignore": "allow-with-description",
        "ts-expect-error": "allow-with-description",
      },
    ],
    "no-restricted-properties": [
      "error",
      ...NO_MOCK_PROPERTIES,
      ...NO_REACT_EFFECT_PROPERTIES,
      ...NO_REACT_CONTEXT_PROPERTIES,
      NO_JSON_PARSE,
    ],
    "no-restricted-imports": ["error", { paths: [NO_REACT_EFFECTS, NO_REACT_CONTEXT] }],
    "no-global-assign": "error",
    "no-extend-native": "error",
    "no-restricted-globals": [
      "error",
      {
        name: "process",
        message:
          "Take it as a DIY capability (fs, clock, spawn, env...) from the entry point; only the entry files touch it.",
      },
      {
        name: "globalThis",
        message:
          "Take it as a DIY capability (fs, clock, spawn, env...) from the entry point; only the entry files touch it.",
      },
      {
        name: "Date",
        message:
          "Take it as a DIY capability (fs, clock, spawn, env...) from the entry point; only the entry files touch it.",
      },
      {
        name: "performance",
        message:
          "Take it as a DIY capability (fs, clock, spawn, env...) from the entry point; only the entry files touch it.",
      },
      {
        name: "fetch",
        message: "Take it as the http capability from the entry point; only the entry files touch it.",
      },
    ],
    "no-empty": "error",
    "typescript/no-floating-promises": "error",
    "typescript/no-misused-promises": "error",
    // Off: each use of `_` and of a helper inside a function was right, and needed an exception (ADR 84).
    "no-underscore-dangle": "off",
    "unicorn/consistent-function-scoping": "off",
    "no-unused-vars": [
      "error",
      {
        ignoreUsingDeclarations: true,
        varsIgnorePattern: "^_",
        argsIgnorePattern: "^_",
        caughtErrorsIgnorePattern: "^_",
        destructuredArrayIgnorePattern: "^_",
      },
    ],
    "no-shadow": "error",
    "import/first": "error",
    "aula/no-inline-import-type": "error",
    "import/no-anonymous-default-export": "error",
    "import/no-duplicates": "error",
    "aula/no-swallow": "error",
    "aula/no-default-parameters": "error",
    "aula/no-re-export": "error",
    "aula/no-useless-function-forwarder": "error",
    "aula/no-useless-type-alias": "error",
    "aula/no-strict-nullish-comparison": "error",
    "aula/no-incomplete-nullish-types": "error",
    "aula/no-nullish-coalesce-noop": "error",
    "aula/no-inline-iife": "error",
    "aula/no-catch": "error",
    "aula/no-own-error-check": "error",
    "aula/keep-cause": "error",
    // A package uses another one only by its name: no path leaves its folder (ADR 84).
    "aula/stay-in-package": "error",
  },
  // `vite build` and the script of the contract write these files. The plugin is the code of aula.
  ignorePatterns: ["generated/**", "dist/**", "storybook-static/**", "src/contract.ts", "lint/**", "oxlint.config.ts"],
  overrides: [
    REACT,
    CLICKS,
    // The entry, which makes the capabilities.
    { files: ["src/main.tsx"], rules: { "no-restricted-globals": "off" } },
    // `Date.parse` of a time of the server reads no clock.
    { files: ["src/board/texts.ts"], rules: { "no-restricted-globals": "off" } },
    // A test, a story and a configuration are entries too.
    {
      files: ["test/**", "stories/**", ".storybook/**", "*.config.ts"],
      rules: { "no-restricted-globals": "off", "import/no-anonymous-default-export": "off" },
    },
  ],
  settings: { react: { version: "19.3" } },
});
