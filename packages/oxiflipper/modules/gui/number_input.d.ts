/** Asks for a whole number. */

import type { Contract } from "../event_loop.js";
import type { ViewWith } from "../gui.js";

export * as default from "./number_input.js";

export interface Properties {
  header?: string;
  minValue?: number;
  maxValue?: number;
  defaultValue?: number;
}

export interface NumberInput extends ViewWith<Properties> {
  readonly input: Contract<number>;
}

export declare function make(): NumberInput;
export declare function makeWith(properties: Properties): NumberInput;
