// The build of the web app: the files of `dist/app/`, each with the hash of its content in its name, and the two HTML documents
// of the server. The React Compiler, Tailwind and the colours come from `aula-ui`.
//
// `aula-ui` is TypeScript in `node_modules`, and Node runs no TypeScript there. So Vite itself loads this file:
// `--configLoader runner`.
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

import { KUMO_BODY } from "aula-ui/kumo";
import { PAGE_STYLE } from "aula-ui/page-tokens";
import { stylesheet } from "aula-ui/stylesheet";
import { reactCompiler } from "aula-ui/web-build";
import { defineConfig, type Plugin } from "vite";

import { MODE_SCRIPT } from "./src/mode.ts";

/** `aula-ui` looks for the classes of Kumo in its own `node_modules`, and pnpm puts Kumo beside it. */
const KUMO = { folder: dirname(fileURLToPath(import.meta.resolve("@cloudflare/kumo"))), files: ["**/*.js"] };
const OURS = { folder: import.meta.dirname, files: ["src", "vite.config.ts"] };

const html = (css: string, head: string, body: string): string => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>repolice</title>
<link rel="icon" href="data:,">
<style>${PAGE_STYLE}</style>
<script>${MODE_SCRIPT}</script>
<link rel="stylesheet" href="/${css}">
${head}</head>
<body class="bg-page-canvas font-app text-kumo-default ${KUMO_BODY}">
${body}
</body>
</html>
`;

/** Writes the stylesheet and the two documents. The server puts its data at each comment. */
function documents(): Plugin {
  return {
    name: "repolice-documents",
    async generateBundle(_, bundle) {
      const source = await stylesheet(OURS, KUMO);
      const css = this.getFileName(this.emitFile({ type: "asset", name: "app.css", source }));
      const entry = Object.values(bundle).find((file) => file.type === "chunk" && file.isEntry);
      if (entry == null) this.error("the build has no entry");
      const page = html(
        css,
        `<script type="module" src="/${entry.fileName}"></script>\n`,
        `<script data-page="app" type="application/json"><!--page--></script>\n<div id="app"></div>`,
      );
      const message = html(
        css,
        "",
        `<main class="mx-auto flex max-w-[560px] flex-col gap-4 px-4 py-16 text-[14px] leading-5"><p class="wrap-anywhere"><!--message--></p><p><a class="underline" href="/">Home</a></p></main>`,
      );
      this.emitFile({ type: "asset", fileName: "page.html", source: page });
      this.emitFile({ type: "asset", fileName: "message.html", source: message });
    },
  };
}

export default defineConfig({
  plugins: [reactCompiler(), documents()],
  oxc: { jsx: { runtime: "automatic", importSource: "react" } },
  build: {
    target: "es2024",
    chunkSizeWarningLimit: 1000,
    rollupOptions: {
      input: { app: "src/main.tsx" },
      output: {
        entryFileNames: "app/[name]-[hash].js",
        chunkFileNames: "app/[name]-[hash].js",
        assetFileNames: "app/[name]-[hash][extname]",
      },
      // Each file of Kumo says "use client", which a bundle for the browser does not need.
      onLog: (level, log, write) => {
        if (log.code !== "MODULE_LEVEL_DIRECTIVE") write(level, log);
      },
    },
  },
});
