export * from "../modules/vgm.js";
export * as default from "./vgm.js";

/**
 * Waits until the device turned by `angle`, and gives by how much it did.
 *
 * Gives undefined when it did not within `timeout` milliseconds, which is 3000 when it is left out.
 */
export declare function deltaYaw(angle: number, timeout?: number): number | undefined;
