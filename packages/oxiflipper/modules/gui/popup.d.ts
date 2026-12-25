/** A message that can go away by itself. */

import type { Contract } from "../event_loop.js";
import type { ViewWith } from "../gui.js";
import type { Icon } from "./icon.js";

export * as default from "./popup.js";

export interface Properties {
  header?: string;
  text?: string;
  /** Milliseconds until the event `timeout`. The message stays when it is left out. */
  timeout?: number;
  /** Beside the text. Oxiflipper only. */
  icon?: Icon;
}

export interface Popup extends ViewWith<Properties> {
  /** The time is over. The script says what shows next. */
  readonly timeout: Contract;
}

export declare function make(): Popup;
export declare function makeWith(properties: Properties): Popup;
