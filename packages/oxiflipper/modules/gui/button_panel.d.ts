/** Buttons with pictures at any place, like a remote control. It is 64 dots wide and 128 high. */

import type { Contract } from "../event_loop.js";
import type { Font, InputType, ViewOf } from "../gui.js";
import type { Icon } from "./icon.js";

export * as default from "./button_panel.js";

/** How many columns and rows the arrow keys move in. */
export interface Properties {
  matrixSizeX?: number;
  matrixSizeY?: number;
}

export interface Button {
  type: "button";
  x: number;
  y: number;
  /** The column that the arrow keys find it in, from 0. */
  matrixX: number;
  /** The row that the arrow keys find it in, from 0. */
  matrixY: number;
  icon: Icon;
  iconSelected: Icon;
}

export interface Label {
  type: "label";
  x: number;
  y: number;
  font: Font;
  text: string;
}

export interface Picture {
  type: "icon";
  x: number;
  y: number;
  icon: Icon;
}

export type Part = Button | Label | Picture;

export interface ButtonPanel extends ViewOf<Properties, Part> {
  /** `index` counts the buttons only, in the order in which they were given. */
  readonly input: Contract<{ index: number; type: InputType }>;
}

export declare function make(): ButtonPanel;
export declare function makeWith(properties: Properties, parts?: readonly Part[]): ButtonPanel;
