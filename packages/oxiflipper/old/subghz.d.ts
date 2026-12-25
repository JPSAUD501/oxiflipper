import type { Settings } from "../modules/subghz.js";

export * from "../modules/subghz.js";
export * as default from "./subghz.js";

/** Has to come before everything else. */
export declare function setup(settings?: Settings): void;

/**
 * Sends a `.sub` file. The person is asked first, and the display shows that it sends.
 *
 * Gives false when the person refused or stopped it.
 *
 * @param repeat how many times. Left out, a recording goes once and a known signal 10 times
 */
export declare function transmitFile(path: string, repeat?: number): boolean;
