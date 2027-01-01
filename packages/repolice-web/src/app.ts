// The web app, declared one time from the Rust types of the server (contract.ts). Each link, each action and each check of
// the data of a page comes from it.
import { defineApp } from "aula-inertia";

import { declaration } from "./contract.ts";

export const app = defineApp(declaration);

export type AppDecl = typeof app.decl;
