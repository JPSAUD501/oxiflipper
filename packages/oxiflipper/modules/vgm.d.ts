/** How the device is held, by the sensor of the Video Game Module. Angles are in degrees. Without it all is undefined. */

export * as default from "./vgm.js";

export declare function getPitch(): number | undefined;
export declare function getRoll(): number | undefined;
export declare function getYaw(): number | undefined;
/**
 * Waits until the device turned by `angle`, and gives by how much it did.
 *
 * Gives undefined when it did not within `timeout` milliseconds, which is 3000 when it is left out.
 */
export declare function deltaYaw(angle: number, timeout?: number): Promise<number | undefined>;
