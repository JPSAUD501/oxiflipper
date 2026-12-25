/** A list to choose from with a picture before each row, like the main menu. */

import type { Contract } from "../event_loop.js";
import type { ViewOf } from "../gui.js";
import type { Icon } from "./icon.js";

export * as default from "./menu.js";

/** Nothing can be set. */
export interface Properties {}

export interface Row {
  icon: Icon;
  label: string;
}

export interface Menu extends ViewOf<Properties, Row> {
  /** The position of the row, from 0. */
  readonly chosen: Contract<number>;
}

export declare function make(): Menu;
export declare function makeWith(properties: Properties, rows?: readonly Row[]): Menu;
