// Shows a page with example data and no server, as the Storybook of aula does. Its links have their real address, and a visit does
// nothing.
import { Capabilities } from "@beff/diy";
import { App, router } from "@inertiajs/react";
import type { ComponentType } from "react";

import { app } from "../src/app.ts";
import type { AppCapability } from "../src/capabilities.ts";

// The pages ask for new data each five seconds. There is no server here.
router.on("before", () => false);

const capabilities = Capabilities.create<AppCapability>({
  inertia: {
    href: (link) => app.href(link),
    visit: () => {},
    visitQuery: () => {},
    replace: () => {},
    push: () => {},
    post: async () => {},
  },
  mode: {
    isDark: () => document.documentElement.getAttribute("data-mode") === "dark",
    subscribe: () => () => {},
  },
  clipboard: { writeText: async () => {} },
});

export function PageStory<P extends object>({
  page: Page,
  props,
}: {
  readonly page: ComponentType<P & { readonly capabilities: Capabilities<AppCapability> }>;
  readonly props: P;
}) {
  const Shown = (shown: P) => <Page {...shown} capabilities={capabilities} />;
  return (
    <App
      initialComponent={Shown}
      resolveComponent={() => Shown}
      initialPage={{
        component: "Story",
        props: { errors: {}, ...props },
        url: "/",
        version: null,
        rescuedProps: [],
        flash: {},
        rememberedState: {},
      }}
    >
      {({ renderPage }) => renderPage()}
    </App>
  );
}
