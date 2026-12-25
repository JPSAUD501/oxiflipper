/** Says that the script is busy. */

import type { ViewWith } from "../gui.js";

export * as default from "./loading.js";

/** Nothing can be set. */
export interface Properties {}

export interface Loading extends ViewWith<Properties> {}

export declare function make(): Loading;
export declare function makeWith(properties: Properties): Loading;
