/** Buttons one under the other, which also tell how long they are held. */

import type { Contract } from "../event_loop.js";
import type { InputType, ViewOf } from "../gui.js";

export * as default from "./button_menu.js";

export interface Properties {
  header?: string;
}

export interface Button {
  /** `control` is set apart from the others, for what is about the list itself, such as "Add". */
  type: "common" | "control";
  label: string;
}

export interface ButtonMenu extends ViewOf<Properties, Button> {
  readonly input: Contract<{ index: number; type: InputType }>;
}

export declare function make(): ButtonMenu;
export declare function makeWith(properties: Properties, buttons?: readonly Button[]): ButtonMenu;
