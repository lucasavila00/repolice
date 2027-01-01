// The web app in the browser: Inertia shows the component of each page that the server sends.
import { Capabilities } from "@beff/diy";
import { createInertiaApp, http, router } from "@inertiajs/react";
import { missingChunks } from "aula-inertia/missing-chunks";
import { keepVersion, versionCheck } from "aula-inertia/new-version";
import { inertia, resolve } from "aula-inertia/react";
import { crashOf } from "aula-ui/crash";
import { CrashScreen } from "aula-ui/crash-screen";
import { createRoot } from "react-dom/client";

import { app } from "./app.ts";
import type { AppCapability } from "./capabilities.ts";
import { mode } from "./mode.ts";
import { pages } from "./pages.tsx";

const capabilities = Capabilities.create<AppCapability>({
  inertia: inertia(app, router, () => window.location.href),
  mode: mode(window),
  clipboard: { writeText: (text) => navigator.clipboard.writeText(text) },
});

const element = document.getElementById("app");
if (element == null) throw new Error("the document has no #app");
const root = createRoot(element, { onUncaughtError: (error) => fail(error) });

/** The first error that no code handled takes the place of the page. */
let failed = false;
function fail(error: unknown): void {
  if (failed || chunks.waits(error)) return;
  failed = true;
  const crash = crashOf(error, null);
  root.render(
    <CrashScreen
      crash={crash}
      report={[`repolice: ${window.location.href}`, navigator.userAgent, crash.message, ...crash.stack].join("\n")}
      strings={{
        stopped: "The page stopped because of an error.",
        bugReport: "Bug report",
        reload: "Reload",
        copyBugReport: "Copy a bug report",
        copied: "Copied",
        atPlace: (place) => `at ${place}`,
      }}
      reload={() => window.location.reload()}
      copy={(text) => navigator.clipboard.writeText(text)}
    />,
  );
}

// After a release, a file of the old web app can be gone: the tab then loads the new one.
const chunks = missingChunks(
  versionCheck(
    (url, options) => router.visit(url, options),
    () => window.location.href,
  ),
  fail,
);
window.addEventListener("vite:preloadError", (event) => chunks.missing(event.payload));
window.addEventListener("error", (event) => fail(event.error ?? event.message));
window.addEventListener("unhandledrejection", (event) => fail(event.reason));

void createInertiaApp({
  title: (title) => (title === "" ? "repolice" : `${title} · repolice`),
  resolve: resolve(capabilities, app, pages),
  setup: ({ App, props }) => {
    // oxlint-disable-next-line no-restricted-properties -- the library checks the value that it gets
    keepVersion(http, props.initialPage.version, JSON.parse, (url) => window.location.assign(url));
    root.render(<App {...props} />);
  },
});
