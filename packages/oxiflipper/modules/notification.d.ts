/** Light, sound and vibration. What the person switched off stays off. */

export * as default from "./notification.js";

export type Color = "red" | "green" | "blue" | "yellow" | "cyan" | "magenta";

/** The signal of the firmware for something that went well. */
export declare function success(): void;
/** The signal of the firmware for something that failed. */
export declare function error(): void;
export declare function blink(color: Color, length: "short" | "long"): void;

/** Up to 5000 ms. Oxiflipper only, feature `notification-custom`. */
export declare function vibrate(milliseconds: number): void;
/** Up to 5000 ms. Oxiflipper only, feature `notification-custom`. */
export declare function tone(hertz: number, milliseconds: number): void;
/** The light of the display. Oxiflipper only, feature `notification-custom`. */
export declare function light(on: boolean): void;
