/** A drawing of 128 by 64 dots, made of elements. The place 0, 0 is at the top left. */

import type { Contract } from "../event_loop.js";
import type { Font, InputType, ViewOf } from "../gui.js";
import type { IconData } from "./icon.js";

export * as default from "./widget.js";

/** Nothing can be set. */
export interface Properties {}

/** Which point of the text is at its place: top, center or bottom, and then left, middle or right. */
export type Align = `${"t" | "c" | "b"}${"l" | "m" | "r"}`;

export interface Text {
  element: "string" | "string_multiline";
  x: number;
  y: number;
  align: Align;
  font: Font;
  text: string;
}

/** A text that is broken into lines to fit a box. */
export interface TextBox {
  element: "text_box";
  x: number;
  y: number;
  w: number;
  h: number;
  align: Align;
  font: Font;
  text: string;
  /** Ends a text that does not fit with "...". */
  stripToDots: boolean;
}

/** A text in a box that Up and Down go through. */
export interface TextScroll {
  element: "text_scroll";
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
}

/** One of the three answers at the foot, for the keys Left, OK and Right. */
export interface Button {
  element: "button";
  button: "left" | "center" | "right";
  text: string;
}

export interface Picture {
  element: "icon";
  x: number;
  y: number;
  iconData: IconData;
}

export interface Rectangle {
  element: "rect";
  x: number;
  y: number;
  w: number;
  h: number;
  radius: number;
  fill: boolean;
}

/** `x` and `y` are its middle. */
export interface Circle {
  element: "circle";
  x: number;
  y: number;
  radius: number;
  fill: boolean;
}

export interface Line {
  element: "line";
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export type Element = Text | TextBox | TextScroll | Button | Picture | Rectangle | Circle | Line;

export interface Widget extends ViewOf<Properties, Element> {
  /** A button at the foot was used. */
  readonly button: Contract<{ key: Button["button"]; type: InputType }>;
}

export declare function make(): Widget;
export declare function makeWith(properties: Properties, elements?: readonly Element[]): Widget;
