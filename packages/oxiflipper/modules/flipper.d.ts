/** What the device is. */

export * as default from "./flipper.js";

export declare function getModel(): string;
/** The name that the device came with, or that the person gave it. */
export declare function getName(): string;
/** 0 to 100. */
export declare function getBatteryCharge(): number;
/** `momentum`: old scripts look here for the modules that they can use, and those of Momentum are here. */
export declare const firmwareVendor: string;
/** The real name, `Oxiflipper`. Undefined on other firmwares. */
export declare const firmwareName: string | undefined;
/** The version of the modules: the large number, and the small one. */
export declare const jsSdkVersion: [major: number, minor: number];
