// What the pages use of the browser. The entry (main.tsx) makes the bag one time, and each page gets it as its prop
// `capabilities`.
import type { Capability } from "@beff/diy";
import type { InertiaCapability } from "aula-inertia/react";

import type { AppDecl } from "./app.ts";
import type { Mode } from "./mode.ts";

export type AppInertia = InertiaCapability<AppDecl>;
export type ModeCapability = Capability<"mode", Mode>;
/** The clipboard of the browser. */
export type ClipboardCapability = Capability<"clipboard", { writeText(text: string): Promise<void> }>;
export type AppCapability = AppInertia | ModeCapability | ClipboardCapability;
