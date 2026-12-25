/** A list to choose from. The rows are texts, given as children or as `items`. */

import type { Contract } from "../event_loop.js";
import type { ViewOf } from "../gui.js";

export * as default from "./submenu.js";

export interface Properties {
  header?: string;
  items?: readonly string[];
}

export interface Submenu extends ViewOf<Properties, string> {
  /** The position of the row, from 0. */
  readonly chosen: Contract<number>;
}

export declare function make(): Submenu;
export declare function makeWith(properties: Properties, rows?: readonly string[]): Submenu;
