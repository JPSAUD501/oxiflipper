/** A screen with nothing on it but the name of the script. */

import type { ViewWith } from "../gui.js";

export * as default from "./empty_screen.js";

/** Nothing can be set. */
export interface Properties {}

export interface EmptyScreen extends ViewWith<Properties> {}

export declare function make(): EmptyScreen;
export declare function makeWith(properties: Properties): EmptyScreen;
