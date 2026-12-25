/** Asks for bytes, on a keyboard of 0 to F. */

import type { Bytes } from "../../shared/bytes.js";
import type { Contract } from "../event_loop.js";
import type { ViewWith } from "../gui.js";

export * as default from "./byte_input.js";

export interface Properties {
  header?: string;
  /** How many bytes. 4 when it is left out. */
  length?: number;
  /** At most `length` bytes. */
  defaultData?: Bytes;
}

export interface ByteInput extends ViewWith<Properties> {
  readonly input: Contract<ArrayBuffer>;
}

export declare function make(): ByteInput;
export declare function makeWith(properties: Properties): ByteInput;
