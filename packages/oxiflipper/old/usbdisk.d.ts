export * from "../modules/usbdisk.js";
export * as default from "./usbdisk.js";

/** Makes an empty image. `size` is in bytes, up to 2 GB. */
export declare function createImage(path: string, size: number): void;
export declare function start(path: string): void;
export declare function stop(): void;
