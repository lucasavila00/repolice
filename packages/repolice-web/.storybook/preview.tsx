import type { Preview } from "@storybook/react-vite";
import { KUMO_BODY } from "aula-ui/kumo";
import { PAGE_STYLE } from "aula-ui/page-tokens";

const style = document.createElement("style");
style.textContent = PAGE_STYLE;
document.head.prepend(style);
document.body.classList.add("bg-page-canvas", "font-app", "text-kumo-default", ...KUMO_BODY.split(" "));

const preview: Preview = {
  globalTypes: {
    mode: {
      description: "The mode of the page",
      toolbar: { title: "Mode", icon: "contrast", items: ["light", "dark"], dynamicTitle: true },
    },
  },
  initialGlobals: { mode: "light" },
  parameters: { layout: "fullscreen" },
  decorators: [
    (Story, { globals }) => {
      document.documentElement.setAttribute("data-mode", globals["mode"] === "dark" ? "dark" : "light");
      return <Story />;
    },
  ],
};

export default preview;
