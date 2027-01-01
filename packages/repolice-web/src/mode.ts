// The mode of the page, light or dark: the one of the computer. Kumo reads `data-mode` of the root element.

const DARK = "(prefers-color-scheme: dark)";

/** Puts the mode on the page, and again after each change. `MODE_SCRIPT` has its source, so it names nothing outside its body. */
function showMode(page: Pick<Window, "matchMedia" | "document">, query: string): void {
  const dark = page.matchMedia(query);
  const show = (): void => page.document.documentElement.setAttribute("data-mode", dark.matches ? "dark" : "light");
  show();
  dark.addEventListener("change", show);
}

/** The inline script of the head: the mode is there before the first paint. */
export const MODE_SCRIPT = `(${showMode.toString()})(window,${JSON.stringify(DARK)});`;

/** The mode, for a part that draws on a canvas (`useSyncExternalStore`). */
export interface Mode {
  readonly isDark: () => boolean;
  readonly subscribe: (changed: () => void) => () => void;
}

export function mode(page: Pick<Window, "matchMedia">): Mode {
  const dark = page.matchMedia(DARK);
  return {
    isDark: () => dark.matches,
    subscribe: (changed) => {
      dark.addEventListener("change", changed);
      return () => dark.removeEventListener("change", changed);
    },
  };
}
