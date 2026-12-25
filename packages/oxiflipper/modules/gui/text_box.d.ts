/** A long text, which Up and Down go through. */

import type { ViewWith } from "../gui.js";

export * as default from "./text_box.js";

export interface Properties {
  text?: string;
  /** `hex` has letters of one width. */
  font?: "text" | "hex";
  /** Which end of the text shows first. */
  focus?: "start" | "end";
}

export interface TextBox extends ViewWith<Properties> {}

export declare function make(): TextBox;
export declare function makeWith(properties: Properties): TextBox;
