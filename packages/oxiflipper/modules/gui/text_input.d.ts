/** Asks for a text. */

import type { Contract } from "../event_loop.js";
import type { ViewWith } from "../gui.js";

export * as default from "./text_input.js";

export interface Properties {
  header?: string;
  minLength?: number;
  /** 32 when it is left out. */
  maxLength?: number;
  defaultText?: string;
  /** The first letter that is typed takes the place of `defaultText`. */
  defaultTextClear?: boolean;
  /** Offers the signs that the name of a file cannot have, too. */
  illegalSymbols?: boolean;
}

export interface TextInput extends ViewWith<Properties> {
  readonly input: Contract<string>;
}

export declare function make(): TextInput;
export declare function makeWith(properties: Properties): TextInput;
