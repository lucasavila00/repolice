// The Storybook of the pages (`pnpm storybook`), in the same way as the one of aula. The stylesheet and the React Compiler come
// from `aula-ui`, as in vite.config.ts.
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

import type { StorybookConfig } from "@storybook/react-vite";
import { stylesheet } from "aula-ui/stylesheet";
import { reactCompiler } from "aula-ui/web-build";
import type { Plugin } from "vite";

const styles = (): Promise<string> =>
  stylesheet(
    { folder: dirname(import.meta.dirname), files: ["src", "stories", ".storybook"] },
    { folder: dirname(fileURLToPath(import.meta.resolve("@cloudflare/kumo"))), files: ["**/*.js"] },
  );

const appStyles: Plugin = {
  name: "repolice-stylesheet",
  configureServer(server) {
    server.middlewares.use("/app.css", (_, response) => {
      void styles().then((css) => response.setHeader("Content-Type", "text/css; charset=utf-8").end(css));
    });
  },
  async generateBundle() {
    this.emitFile({ type: "asset", fileName: "app.css", source: await styles() });
  },
};

const config: StorybookConfig = {
  stories: ["../stories/*.stories.tsx"],
  framework: { name: "@storybook/react-vite", options: { builder: { viteConfigPath: ".storybook/vite.config.ts" } } },
  core: { disableTelemetry: true },
  viteFinal: (vite) => ({ ...vite, plugins: [...(vite.plugins ?? []), reactCompiler(), appStyles] }),
};

export default config;
