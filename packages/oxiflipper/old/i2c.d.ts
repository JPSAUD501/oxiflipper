import type { Data } from "../modules/i2c.js";

export * from "../modules/i2c.js";
export * as default from "./i2c.js";

/** Whether a chip answers at this address. */
export declare function isDeviceReady(address: number, timeout?: number): boolean;
/** Gives false when no chip took it. */
export declare function write(address: number, data: Data, timeout?: number): boolean;
/** Gives undefined when no chip answered. */
export declare function read(address: number, length: number, timeout?: number): ArrayBuffer | undefined;
/** Writes, such as the number of a register, and reads without letting go of the wires. */
export declare function writeRead(
  address: number,
  data: Data,
  length: number,
  timeout?: number,
): ArrayBuffer | undefined;
