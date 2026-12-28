/** A question with up to three answers. An answer without a text is not there. */

import type { Contract } from "../event_loop.js";
import type { ViewWith } from "../gui.js";
import type { Icon } from "./icon.js";

export * as default from "./dialog.js";

export interface Properties {
  header?: string;
  text?: string;
  left?: string;
  center?: string;
  right?: string;
  /** Beside the text. Oxiflipper only. */
  icon?: Icon;
}

export interface Dialog extends ViewWith<Properties> {
  /** The answer that was chosen. */
  readonly input: Contract<"left" | "center" | "right">;
}

export declare function make(): Dialog;
export declare function makeWith(properties: Properties): Dialog;
