/** Asks for a text. */

import type { Contract } from "../event_loop.js";
import type { ViewWith } from "../gui.js";

export * as default from "./text_input.js";

export interface Properties {
  header?: string;
  /** In characters, and 1 when it is left out. With 0 the person can leave the text empty. */
  minLength?: number;
  /**
   * In characters: 32 when it is left out, and 256 at most. A longer `defaultText` makes room for itself, and it is an
   * error to set less than the characters of the one that is there.
   */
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
