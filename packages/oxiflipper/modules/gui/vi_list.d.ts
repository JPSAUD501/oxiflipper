/** Settings: rows with a name and a value, which Left and Right change. */

import type { Contract } from "../event_loop.js";
import type { ViewOf } from "../gui.js";

export * as default from "./vi_list.js";

/** Nothing can be set. */
export interface Properties {}

export interface Setting {
  label: string;
  variants: readonly string[];
  /** The position of the variant that shows first. 0 when it is left out. */
  defaultSelected?: number;
}

export interface SettingsList extends ViewOf<Properties, Setting> {
  /** Which row changed, and the position of its new variant. */
  readonly valueUpdate: Contract<{ itemIndex: number; valueIndex: number }>;
}

export declare function make(): SettingsList;
export declare function makeWith(properties: Properties, settings?: readonly Setting[]): SettingsList;
