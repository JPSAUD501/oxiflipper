/** A keyboard and a mouse for a computer or a phone, by the cable or by Bluetooth. */

export * as default from "./badusb.js";

type Letter =
  | "a" | "b" | "c" | "d" | "e" | "f" | "g" | "h" | "i" | "j" | "k" | "l" | "m"
  | "n" | "o" | "p" | "q" | "r" | "s" | "t" | "u" | "v" | "w" | "x" | "y" | "z";

type Digit = "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9";

type Sign =
  | "\n" | " " | "!" | "\"" | "#" | "$" | "%" | "&" | "'" | "(" | ")" | "*" | "+" | "," | "-" | "." | "/"
  | ":" | ";" | "<" | "=" | ">" | "?" | "@" | "[" | "\\" | "]" | "^" | "_" | "`" | "{" | "|" | "}" | "~";

/** Keys that change what another key does. Those with an R are on the right: `RALT` is AltGr. */
export type ModifierKey = "CTRL" | "SHIFT" | "ALT" | "GUI" | "RCTRL" | "RSHIFT" | "RALT" | "RGUI";

export type MainKey =
  | "UP" | "DOWN" | "LEFT" | "RIGHT"
  | "ENTER" | "PAUSE" | "CAPSLOCK" | "DELETE" | "BACKSPACE" | "END" | "ESC" | "HOME" | "INSERT" | "NUMLOCK"
  | "PAGEUP" | "PAGEDOWN" | "PRINTSCREEN" | "SCROLLLOCK" | "SPACE" | "TAB" | "MENU"
  | "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12"
  | "F13" | "F14" | "F15" | "F16" | "F17" | "F18" | "F19" | "F20" | "F21" | "F22" | "F23" | "F24"
  | "NUM0" | "NUM1" | "NUM2" | "NUM3" | "NUM4" | "NUM5" | "NUM6" | "NUM7" | "NUM8" | "NUM9"
  | Letter | Uppercase<Letter> | Digit | Sign;

/** A key by its name, or by its number of 0 to 255 in the list of USB. */
export type KeyCode = MainKey | ModifierKey | number;

/** The keys that players and laptops have. */
export type MediaKey =
  | "POWER" | "REBOOT" | "SLEEP" | "LOGOFF"
  | "EXIT" | "HOME" | "BACK" | "FORWARD" | "REFRESH" | "SNAPSHOT"
  | "PLAY" | "PAUSE" | "PLAY_PAUSE" | "NEXT_TRACK" | "PREV_TRACK" | "STOP" | "EJECT"
  | "MUTE" | "VOLUME_UP" | "VOLUME_DOWN" | "FN" | "BRIGHT_UP" | "BRIGHT_DOWN";

export type MouseButton = "left" | "middle" | "right";

export interface Settings {
  /** The number of the maker, of 0 to 65535. */
  vid?: number;
  /** The number of the product, of 0 to 65535. */
  pid?: number;
  mfrName?: string;
  prodName?: string;
  /** A file `.kl` for a computer that has another keyboard than the American one. */
  layoutPath?: string;
  /** Without it the cable is used. The names and numbers above are for the cable only. Oxiflipper only. */
  by?: "bluetooth";
}

/** Has to come before everything else. */
export declare function setup(settings?: Settings): Promise<void>;
/** Lets go of all keys, and gives the USB port back. */
export declare function quit(): Promise<void>;
/** Whether a computer is there and listens. */
export declare function isConnected(): boolean;

/** Presses and lets go. One key, with the modifiers before it: `press("CTRL", "SHIFT", "ESC")`. */
export declare function press(...keys: [...modifiers: ModifierKey[], key: KeyCode]): Promise<void>;
/** Keeps up to six keys down, and any number of modifiers, until `release`. */
export declare function hold(...keys: [KeyCode, ...KeyCode[]]): Promise<void>;
/** Lets go of these keys, or of all when there are none. */
export declare function release(...keys: KeyCode[]): Promise<void>;

/** Types a text, with `delay` milliseconds after each letter. */
export declare function print(text: string, delay?: number): Promise<void>;
/** As `print`, and then Enter. */
export declare function println(text: string, delay?: number): Promise<void>;
/** Types by the numbers of the letters, with Alt held. Works in Windows with any keyboard. */
export declare function altPrint(text: string, delay?: number): Promise<void>;
/** As `altPrint`, and then Enter. */
export declare function altPrintln(text: string, delay?: number): Promise<void>;

/** Moves the mouse: right and down are positive. Oxiflipper only, feature `badusb-mouse`. */
export declare function move(x: number, y: number): Promise<void>;
/** `left` when it is left out. Oxiflipper only, feature `badusb-mouse`. */
export declare function click(button?: MouseButton): Promise<void>;
/** Up is positive. Oxiflipper only, feature `badusb-mouse`. */
export declare function scroll(lines: number): Promise<void>;
/** Oxiflipper only, feature `badusb-mouse`. */
export declare function media(key: MediaKey): Promise<void>;
