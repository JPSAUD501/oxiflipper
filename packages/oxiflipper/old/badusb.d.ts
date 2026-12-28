import type { KeyCode, MediaKey, MouseButton, Settings } from "../modules/badusb.js";

export * from "../modules/badusb.js";
export * as default from "./badusb.js";

/** Has to come before everything else. */
export declare function setup(settings?: Settings): void;
/** Lets go of all keys, and gives the USB port back. */
export declare function quit(): void;
/** Presses and lets go. One key, and any number of modifiers. */
export declare function press(...keys: [KeyCode, ...KeyCode[]]): void;
/** Keeps up to six keys down, and any number of modifiers, until `release`. */
export declare function hold(...keys: [KeyCode, ...KeyCode[]]): void;
/** Lets go of these keys, or of all when there are none. */
export declare function release(...keys: KeyCode[]): void;
/** Types a text, with `delay` milliseconds after each letter. */
export declare function print(text: string, delay?: number): void;
/** As `print`, and then Enter. */
export declare function println(text: string, delay?: number): void;
/** Types by the numbers of the letters, with Alt held. Works in Windows with any keyboard. */
export declare function altPrint(text: string, delay?: number): void;
/** As `altPrint`, and then Enter. */
export declare function altPrintln(text: string, delay?: number): void;
/** Moves the mouse: right and down are positive. Oxiflipper only, feature `badusb-mouse`. */
export declare function move(x: number, y: number): void;
/** `left` when it is left out. Oxiflipper only, feature `badusb-mouse`. */
export declare function click(button?: MouseButton): void;
/** Up is positive. Oxiflipper only, feature `badusb-mouse`. */
export declare function scroll(lines: number): void;
/** Oxiflipper only, feature `badusb-mouse`. */
export declare function media(key: MediaKey): void;
