/** Sends one packet of Bluetooth again and again, for whoever is near. The person is asked before it starts. */

import type { Bytes } from "../shared/bytes.js";

export * as default from "./blebeacon.js";

export declare function isActive(): boolean;

/**
 * @param mac the 6 bytes of the address
 * @param power 0 to 31, from the weakest to the strongest
 * @param minInterval milliseconds between two packets, 20 to 10240
 * @param maxInterval not less than `minInterval`
 */
export declare function setConfig(mac: Bytes, power?: number, minInterval?: number, maxInterval?: number): void;

/** What is sent: at most 31 bytes, made of parts with their length and kind first. */
export declare function setData(data: Bytes): void;

export declare function start(): Promise<void>;
export declare function stop(): Promise<void>;

/** Whether it goes on when the script is over. */
export declare function keepAlive(keep: boolean): void;
