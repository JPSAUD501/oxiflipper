# The modules of a script

What a script can use on a Flipper Zero with Oxiflipper beside JavaScript itself. This page is made from the types with `npm run page`: change them, and not the page.

`import * as storage from "oxiflipper/storage"` gives a module as it is told here, where what takes time gives a promise. With `require("storage")`, as in Momentum, the script stands still until it is done, and the call gives the value itself. The firmware does not run the first form yet: until its engine has `import` and `await`, a script uses `require`.

- [badusb](#badusb): A keyboard and a mouse for a computer or a phone, by the cable or by Bluetooth.
- [blebeacon](#blebeacon): Sends one packet of Bluetooth again and again, for whoever is near.
- [event_loop](#event_loop): Waits for things to happen, such as a press or the end of a timer, and calls a function for each.
- [flipper](#flipper): What the device is.
- [gpio](#gpio): The pins at the top of the device.
- [gui](#gui): The display.
- [gui/button_menu](#guibutton_menu): Buttons one under the other, which also tell how long they are held.
- [gui/button_panel](#guibutton_panel): Buttons with pictures at any place, like a remote control.
- [gui/byte_input](#guibyte_input): Asks for bytes, on a keyboard of 0 to F.
- [gui/dialog](#guidialog): A question with up to three answers.
- [gui/empty_screen](#guiempty_screen): A screen with nothing on it but the name of the script.
- [gui/file_picker](#guifile_picker): Lets the person choose a file on the card.
- [gui/icon](#guiicon): Pictures for the views: those of the firmware, and those of files.
- [gui/loading](#guiloading): Says that the script is busy.
- [gui/menu](#guimenu): A list to choose from with a picture before each row, like the main menu.
- [gui/number_input](#guinumber_input): Asks for a whole number.
- [gui/popup](#guipopup): A message that can go away by itself.
- [gui/submenu](#guisubmenu): A list to choose from.
- [gui/text_box](#guitext_box): A long text, which Up and Down go through.
- [gui/text_input](#guitext_input): Asks for a text.
- [gui/vi_list](#guivi_list): Settings: rows with a name and a value, which Left and Right change.
- [gui/widget](#guiwidget): A drawing of 128 by 64 dots, made of elements.
- [i2c](#i2c): Chips on two wires: SDA on pin 15, SCL on pin 16.
- [math](#math): The numbers of Momentum's scripts.
- [notification](#notification): Light, sound and vibration.
- [serial](#serial): The serial port on the pins.
- [spi](#spi): Chips on the bus SPI: MOSI on pin 2, MISO on pin 3, CS on pin 4, SCK on pin 5.
- [storage](#storage): Files and folders of the card.
- [subghz](#subghz): The radio below 1 GHz: remote controls, sensors and the like.
- [tests](#tests): A check that fails throws, which ends a script that does not catch it.
- [usbdisk](#usbdisk): Shows an image of a drive to a computer, as a USB stick.
- [vgm](#vgm): How the device is held, by the sensor of the Video Game Module.

## Without a module

```ts
/** Writes the values on the page of the script, with a space between them. */
function print(...values: unknown[]): void;

/** Stands still for this long. Nothing else of the script runs meanwhile: `setTimeout` is for that. */
function delay(milliseconds: number): void;

/** Ends the script with this message. Nothing can catch it. */
function die(message: string): never;

/** The text of one byte, 0 to 255. Above 127 it is a raw byte: the letter `é` is `"é"`, and not `chr(233)`. */
function chr(byte: number): string;

/** Collects the memory that nothing uses. The device does it by itself when it needs to. */
function gc(full?: boolean): void;

/**
 * Runs another script, once for each path, and gives the value of its last statement.
 *
 * With `scope` it runs each time, and its names go into that object. For a file with `import` or `export`, use
 * `import`.
 */
function load(path: string, scope?: object): unknown;

/** The names at the top of all scripts that run. */
var global: { [name: string]: unknown };

/** The folder of this file. */
const __dirname: string;

/** The path of this file. */
const __filename: string;

/**
 * Gives a module of the firmware, by the name that Momentum has for it.
 *
 * In these the script stands still until a call is done. `import * as gui from "oxiflipper/gui"` gives the new form,
 * where what takes time gives a promise.
 */
function require<Name extends keyof OldModules>(name: Name): OldModules[Name];

function require<Name extends keyof OldModules>(name: `${OldPrefix}${Name}`): OldModules[Name];

/** What a firmware can have beside the version 1.0 of the modules. `doesSdkSupport` says whether this one does. */
type SdkFeature =
  | "baseline"
  | "badusb-mouse"
  | "blebeacon"
  | "gpio-pwm"
  | "gui-textinput-illegalsymbols"
  | "gui-widget"
  | "gui-widget-extras"
  | "i2c"
  | "notification-custom"
  | "serial-framing"
  | "spi"
  | "storage-virtual"
  | "subghz"
  | "usbdisk"
  | "usbdisk-createimage"
  | "vgm";

/** Whether the modules are of a version that this script can use. This firmware has 1.0. */
function sdkCompatibilityStatus(
  major: number,
  minor: number,
): "compatible" | "firmwareTooOld" | "firmwareTooNew";

function isSdkCompatible(major: number, minor: number): boolean;

/** Asks the person whether to go on when the version does not fit. */
function checkSdkCompatibility(major: number, minor: number): void;

/** Whether the firmware has all of these. */
function doesSdkSupport(features: readonly SdkFeature[]): boolean;

/** Asks the person whether to go on when the firmware does not have all of these. */
function checkSdkFeatures(features: readonly SdkFeature[]): void;
```

## badusb

A keyboard and a mouse for a computer or a phone, by the cable or by Bluetooth.

```ts
type Letter =
  | "a" | "b" | "c" | "d" | "e" | "f" | "g" | "h" | "i" | "j" | "k" | "l" | "m"
  | "n" | "o" | "p" | "q" | "r" | "s" | "t" | "u" | "v" | "w" | "x" | "y" | "z";

type Digit = "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9";

type Sign =
  | "\n" | " " | "!" | "\"" | "#" | "$" | "%" | "&" | "'" | "(" | ")" | "*" | "+" | "," | "-" | "." | "/"
  | ":" | ";" | "<" | "=" | ">" | "?" | "@" | "[" | "\\" | "]" | "^" | "_" | "`" | "{" | "|" | "}" | "~";

/** Keys that change what another key does. Those with an R are on the right: `RALT` is AltGr. */
type ModifierKey = "CTRL" | "SHIFT" | "ALT" | "GUI" | "RCTRL" | "RSHIFT" | "RALT" | "RGUI";

type MainKey =
  | "UP" | "DOWN" | "LEFT" | "RIGHT"
  | "ENTER" | "PAUSE" | "CAPSLOCK" | "DELETE" | "BACKSPACE" | "END" | "ESC" | "HOME" | "INSERT" | "NUMLOCK"
  | "PAGEUP" | "PAGEDOWN" | "PRINTSCREEN" | "SCROLLLOCK" | "SPACE" | "TAB" | "MENU"
  | "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12"
  | "F13" | "F14" | "F15" | "F16" | "F17" | "F18" | "F19" | "F20" | "F21" | "F22" | "F23" | "F24"
  | "NUM0" | "NUM1" | "NUM2" | "NUM3" | "NUM4" | "NUM5" | "NUM6" | "NUM7" | "NUM8" | "NUM9"
  | Letter | Uppercase<Letter> | Digit | Sign;

/** A key by its name, or by its number of 0 to 255 in the list of USB. */
type KeyCode = MainKey | ModifierKey | number;

/** The keys that players and laptops have. */
type MediaKey =
  | "POWER" | "REBOOT" | "SLEEP" | "LOGOFF"
  | "EXIT" | "HOME" | "BACK" | "FORWARD" | "REFRESH" | "SNAPSHOT"
  | "PLAY" | "PAUSE" | "PLAY_PAUSE" | "NEXT_TRACK" | "PREV_TRACK" | "STOP" | "EJECT"
  | "MUTE" | "VOLUME_UP" | "VOLUME_DOWN" | "FN" | "BRIGHT_UP" | "BRIGHT_DOWN";

type MouseButton = "left" | "middle" | "right";

interface Settings {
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
function setup(settings?: Settings): Promise<void>;

/** Lets go of all keys, and gives the USB port back. */
function quit(): Promise<void>;

/** Whether a computer is there and listens. */
function isConnected(): boolean;

/** Presses and lets go. One key, with the modifiers before it: `press("CTRL", "SHIFT", "ESC")`. */
function press(...keys: [...modifiers: ModifierKey[], key: KeyCode]): Promise<void>;

/** Keeps up to six keys down, and any number of modifiers, until `release`. */
function hold(...keys: [KeyCode, ...KeyCode[]]): Promise<void>;

/** Lets go of these keys, or of all when there are none. */
function release(...keys: KeyCode[]): Promise<void>;

/** Types a text, with `delay` milliseconds after each letter. */
function print(text: string, delay?: number): Promise<void>;

/** As `print`, and then Enter. */
function println(text: string, delay?: number): Promise<void>;

/** Types by the numbers of the letters, with Alt held. Works in Windows with any keyboard. */
function altPrint(text: string, delay?: number): Promise<void>;

/** As `altPrint`, and then Enter. */
function altPrintln(text: string, delay?: number): Promise<void>;

/** Moves the mouse: right and down are positive. Oxiflipper only, feature `badusb-mouse`. */
function move(x: number, y: number): Promise<void>;

/** `left` when it is left out. Oxiflipper only, feature `badusb-mouse`. */
function click(button?: MouseButton): Promise<void>;

/** Up is positive. Oxiflipper only, feature `badusb-mouse`. */
function scroll(lines: number): Promise<void>;

/** Oxiflipper only, feature `badusb-mouse`. */
function media(key: MediaKey): Promise<void>;
```

With `require` the script stands still in `setup`, `quit`, `press`, `hold`, `release`, `print`, `println`, `altPrint`, `altPrintln`, `move`, `click`, `scroll`, `media`.

## blebeacon

Sends one packet of Bluetooth again and again, for whoever is near. The person is asked before it starts.

Told in another place: [`Bytes`](#bytes).

```ts
function isActive(): boolean;

/**
 * @param mac the 6 bytes of the address
 * @param power 0 to 31, from the weakest to the strongest
 * @param minInterval milliseconds between two packets, 20 to 10240
 * @param maxInterval not less than `minInterval`
 */
function setConfig(mac: Bytes, power?: number, minInterval?: number, maxInterval?: number): void;

/** What is sent: at most 31 bytes, made of parts with their length and kind first. */
function setData(data: Bytes): void;

function start(): Promise<void>;

function stop(): Promise<void>;

/** Whether it goes on when the script is over. */
function keepAlive(keep: boolean): void;
```

With `require` the script stands still in `start`, `stop`.

## event_loop

Waits for things to happen, such as a press or the end of a timer, and calls a function for each.

A script that listens to something has to `run` the loop: a subscription alone does not keep it alive.

```ts
/** Something that happens, and gives an `Item` each time. Only `subscribe` can do something with it. */
interface Contract<Item = undefined> {}

interface Subscription {
  /** Ends it. The function is not called again. */
  cancel(): void;
}

/** Hands values from one place of the script to another, in their order. */
interface Queue<Item> {
  /** One event for each value that was sent. */
  readonly input: Contract<Item>;
  /** Gives false when the queue is full, and the value is not in it then. */
  send(value: Item): boolean;
}

/**
 * Calls `callback` each time that the event happens, with the subscription, what the event gives and `state`.
 *
 * A list that the callback gives back takes the place of `state` in the next call, and has to have the same length.
 */
function subscribe<Item, State extends unknown[] | []>(
  contract: Contract<Item>,
  callback: (subscription: Subscription, item: Item, ...state: State) => State | undefined | void | Promise<void>,
  ...state: State
): Subscription;

/** Goes on when `stop` was called. */
function run(): Promise<void>;

function stop(): void;

/** An event after `milliseconds`: once, or again and again. The time starts when somebody subscribes. */
function timer(mode: "oneshot" | "periodic", milliseconds: number): Contract;

/** A queue with room for `length` values. */
function queue<Item = unknown>(length: number): Queue<Item>;
```

With `require` the script stands still in `run`.

## flipper

What the device is.

```ts
function getModel(): string;

/** The name that the device came with, or that the person gave it. */
function getName(): string;

/** 0 to 100. */
function getBatteryCharge(): number;

/** `momentum`: old scripts look here for the modules that they can use, and those of Momentum are here. */
const firmwareVendor: string;

/** The real name, `Oxiflipper`. Undefined on other firmwares. */
const firmwareName: string | undefined;

/** The version of the modules: the large number, and the small one. */
const jsSdkVersion: [major: number, minor: number];
```

## gpio

The pins at the top of the device. They work with 3.3 V.

Told in another place: [`Contract`](#event_loop).

```ts
type PinLabel = "pa7" | "pa6" | "pa4" | "pb3" | "pb2" | "pc3" | "pc1" | "pc0";

/** A pin by its number on the case, or by the name beside it. */
type PinName = 2 | 3 | 4 | 5 | 6 | 7 | 15 | 16 | PinLabel | Uppercase<PinLabel>;

type Pull = "up" | "down";

type Mode =
  | {
      direction: "out";
      /** `open_drain` only pulls down, and is what an output is when this is left out. */
      outMode?: "push_pull" | "open_drain";
      pull?: Pull;
    }
  | {
      direction: "in";
      inMode?: "analog" | "plain_digital";
      pull?: Pull;
    }
  | {
      direction: "in";
      /** For `interrupt`. Both words are the same here. */
      inMode: "interrupt" | "event";
      /** Which change counts: `rising` when it is left out. */
      edge?: "rising" | "falling" | "both";
      pull?: Pull;
    };

interface Pin {
  /** Has to come before everything else. */
  init(mode: Mode): void;
  write(high: boolean): void;
  read(): boolean;
  /** In millivolts, in steps of 10, up to 2500. Needs `inMode: "analog"`. */
  readAnalog(): number;
  /** The level changed, and is this now. Needs `inMode: "interrupt"`. */
  interrupt(): Contract<boolean>;
  /** Only pins 2 and 4 can. */
  isPwmSupported(): boolean;
  /**
   * Switches on and off by itself.
   *
   * @param frequency in Hz
   * @param duty how much of the time it is on, 0 to 100
   */
  pwmWrite(frequency: number, duty: number): void;
  isPwmRunning(): boolean;
  pwmStop(): void;
}

function get(pin: PinName): Pin;
```

## gui

The display. Each screen is a view, made by a module of its own such as `oxiflipper/gui/submenu`, and
`viewDispatcher` says which one shows. The loop of `oxiflipper/event_loop` has to run for the keys to work.

Told in another place: [`Contract`](#event_loop).

```ts
/** A screen that a script made. */
interface View {}

/** A screen with properties, which can change while it shows. */
interface ViewWith<Properties> extends View {
  set<Name extends keyof Properties>(name: Name, value: NonNullable<Properties[Name]>): void;
}

/** A screen made of parts, such as the rows of a list. */
interface ViewOf<Properties, Child> extends ViewWith<Properties> {
  addChild(child: Child): void;
  resetChildren(): void;
  /** Takes all parts away and puts these there. */
  setChildren(children: readonly Child[]): void;
}

/** The letters of the display. `bit_numbers` is another name of `big_numbers`. */
type Font = "primary" | "secondary" | "keyboard" | "big_numbers" | "bit_numbers";

/** What a key did: `short` or `long` comes when it is let go or was held, and `repeat` while it is held. */
type InputType = "press" | "release" | "short" | "long" | "repeat";

interface ViewDispatcher {
  /** Numbers that the script sent to itself with `sendCustom`. */
  readonly custom: Contract<number>;
  /** The person asked for the screen before. */
  readonly navigation: Contract;
  readonly currentView: View | null;
  /** Shows this view. */
  switchTo(view: View): void;
  /** Gives false when too many are waiting, and this one is lost then. */
  sendCustom(event: number): boolean;
  /** `back` leaves the display to the output of the script, and `front` brings the view again. */
  sendTo(place: "front" | "back"): void;
}

const viewDispatcher: ViewDispatcher;
```

## gui/button_menu

Buttons one under the other, which also tell how long they are held.

Told in another place: [`Contract`](#event_loop), [`InputType`](#gui), [`ViewOf`](#gui).

```ts
interface Properties {
  header?: string;
}

interface Button {
  /** `control` is set apart from the others, for what is about the list itself, such as "Add". */
  type: "common" | "control";
  label: string;
}

interface ButtonMenu extends ViewOf<Properties, Button> {
  readonly input: Contract<{ index: number; type: InputType }>;
}

function make(): ButtonMenu;

function makeWith(properties: Properties, buttons?: readonly Button[]): ButtonMenu;
```

## gui/button_panel

Buttons with pictures at any place, like a remote control. It is 64 dots wide and 128 high.

Told in another place: [`Contract`](#event_loop), [`Font`](#gui), [`InputType`](#gui), [`ViewOf`](#gui), [`Icon`](#guiicon).

```ts
/** How many columns and rows the arrow keys move in. */
interface Properties {
  matrixSizeX?: number;
  matrixSizeY?: number;
}

interface Button {
  type: "button";
  x: number;
  y: number;
  /** The column that the arrow keys find it in, from 0. */
  matrixX: number;
  /** The row that the arrow keys find it in, from 0. */
  matrixY: number;
  icon: Icon;
  iconSelected: Icon;
}

interface Label {
  type: "label";
  x: number;
  y: number;
  font: Font;
  text: string;
}

interface Picture {
  type: "icon";
  x: number;
  y: number;
  icon: Icon;
}

type Part = Button | Label | Picture;

interface ButtonPanel extends ViewOf<Properties, Part> {
  /** `index` counts the buttons only, in the order in which they were given. */
  readonly input: Contract<{ index: number; type: InputType }>;
}

function make(): ButtonPanel;

function makeWith(properties: Properties, parts?: readonly Part[]): ButtonPanel;
```

## gui/byte_input

Asks for bytes, on a keyboard of 0 to F.

Told in another place: [`Bytes`](#bytes), [`Contract`](#event_loop), [`ViewWith`](#gui).

```ts
interface Properties {
  header?: string;
  /** How many bytes. 4 when it is left out. */
  length?: number;
  /** At most `length` bytes. */
  defaultData?: Bytes;
}

interface ByteInput extends ViewWith<Properties> {
  readonly input: Contract<ArrayBuffer>;
}

function make(): ByteInput;

function makeWith(properties: Properties): ByteInput;
```

## gui/dialog

A question with up to three answers. An answer without a text is not there.

Told in another place: [`Contract`](#event_loop), [`ViewWith`](#gui), [`Icon`](#guiicon).

```ts
interface Properties {
  header?: string;
  text?: string;
  left?: string;
  center?: string;
  right?: string;
  /** Beside the text. Oxiflipper only. */
  icon?: Icon;
}

interface Dialog extends ViewWith<Properties> {
  /** The answer that was chosen. */
  readonly input: Contract<"left" | "center" | "right">;
}

function make(): Dialog;

function makeWith(properties: Properties): Dialog;
```

## gui/empty_screen

A screen with nothing on it but the name of the script.

Told in another place: [`ViewWith`](#gui).

```ts
/** Nothing can be set. */
interface Properties {}

interface EmptyScreen extends ViewWith<Properties> {}

function make(): EmptyScreen;

function makeWith(properties: Properties): EmptyScreen;
```

## gui/file_picker

Lets the person choose a file on the card.

```ts
/**
 * Gives the path of the file, or undefined when the person went back.
 *
 * @param basePath the folder that it begins in, such as `/ext/subghz`
 * @param extension which files show: `.sub`, several with a bar between them, or `*` for all
 */
function pickFile(basePath: string, extension: string): Promise<string | undefined>;
```

With `require` the script stands still in `pickFile`.

## gui/icon

Pictures for the views: those of the firmware, and those of files.

Told in another place: [`IconName`](#icon-names).

```ts
/** A picture that a view can show. */
interface Icon {}

/** The name that Momentum's types have for `Icon`. */
type IconData = Icon;

function getBuiltin(name: IconName): Icon;

/** Reads a picture in the format FXBM, which the tools of Momentum make from a PNG. */
function loadFxbm(path: string): Promise<Icon>;
```

With `require` the script stands still in `loadFxbm`.

## gui/loading

Says that the script is busy.

Told in another place: [`ViewWith`](#gui).

```ts
/** Nothing can be set. */
interface Properties {}

interface Loading extends ViewWith<Properties> {}

function make(): Loading;

function makeWith(properties: Properties): Loading;
```

## gui/menu

A list to choose from with a picture before each row, like the main menu.

Told in another place: [`Contract`](#event_loop), [`ViewOf`](#gui), [`Icon`](#guiicon).

```ts
/** Nothing can be set. */
interface Properties {}

interface Row {
  icon: Icon;
  label: string;
}

interface Menu extends ViewOf<Properties, Row> {
  /** The position of the row, from 0. */
  readonly chosen: Contract<number>;
}

function make(): Menu;

function makeWith(properties: Properties, rows?: readonly Row[]): Menu;
```

## gui/number_input

Asks for a whole number.

Told in another place: [`Contract`](#event_loop), [`ViewWith`](#gui).

```ts
interface Properties {
  header?: string;
  minValue?: number;
  maxValue?: number;
  defaultValue?: number;
}

interface NumberInput extends ViewWith<Properties> {
  readonly input: Contract<number>;
}

function make(): NumberInput;

function makeWith(properties: Properties): NumberInput;
```

## gui/popup

A message that can go away by itself.

Told in another place: [`Contract`](#event_loop), [`ViewWith`](#gui), [`Icon`](#guiicon).

```ts
interface Properties {
  header?: string;
  text?: string;
  /** Milliseconds until the event `timeout`. The message stays when it is left out. */
  timeout?: number;
  /** Beside the text. Oxiflipper only. */
  icon?: Icon;
}

interface Popup extends ViewWith<Properties> {
  /** The time is over. The script says what shows next. */
  readonly timeout: Contract;
}

function make(): Popup;

function makeWith(properties: Properties): Popup;
```

## gui/submenu

A list to choose from. The rows are texts, given as children or as `items`.

Told in another place: [`Contract`](#event_loop), [`ViewOf`](#gui).

```ts
interface Properties {
  header?: string;
  items?: readonly string[];
}

interface Submenu extends ViewOf<Properties, string> {
  /** The position of the row, from 0. */
  readonly chosen: Contract<number>;
}

function make(): Submenu;

function makeWith(properties: Properties, rows?: readonly string[]): Submenu;
```

## gui/text_box

A long text, which Up and Down go through.

Told in another place: [`ViewWith`](#gui).

```ts
interface Properties {
  text?: string;
  /** `hex` has letters of one width. */
  font?: "text" | "hex";
  /** Which end of the text shows first. */
  focus?: "start" | "end";
}

interface TextBox extends ViewWith<Properties> {}

function make(): TextBox;

function makeWith(properties: Properties): TextBox;
```

## gui/text_input

Asks for a text.

Told in another place: [`Contract`](#event_loop), [`ViewWith`](#gui).

```ts
interface Properties {
  header?: string;
  /** In characters, and 1 when it is left out. With 0 the person can leave the text empty. */
  minLength?: number;
  /**
   * In characters: 32 when it is left out, and 256 at most. A longer `defaultText` makes room for itself, and it is an
   * error to set less than the characters of the one that is there.
   */
  maxLength?: number;
  defaultText?: string;
  /** The first letter that is typed takes the place of `defaultText`. */
  defaultTextClear?: boolean;
  /** Offers the signs that the name of a file cannot have, too. */
  illegalSymbols?: boolean;
}

interface TextInput extends ViewWith<Properties> {
  readonly input: Contract<string>;
}

function make(): TextInput;

function makeWith(properties: Properties): TextInput;
```

## gui/vi_list

Settings: rows with a name and a value, which Left and Right change.

Told in another place: [`Contract`](#event_loop), [`ViewOf`](#gui).

```ts
/** Nothing can be set. */
interface Properties {}

interface Setting {
  label: string;
  variants: readonly string[];
  /** The position of the variant that shows first. 0 when it is left out. */
  defaultSelected?: number;
}

interface SettingsList extends ViewOf<Properties, Setting> {
  /** Which row changed, and the position of its new variant. */
  readonly valueUpdate: Contract<{ itemIndex: number; valueIndex: number }>;
}

function make(): SettingsList;

function makeWith(properties: Properties, settings?: readonly Setting[]): SettingsList;
```

## gui/widget

A drawing of 128 by 64 dots, made of elements. The place 0, 0 is at the top left.

Told in another place: [`Contract`](#event_loop), [`Font`](#gui), [`InputType`](#gui), [`ViewOf`](#gui), [`IconData`](#guiicon).

```ts
/** Nothing can be set. */
interface Properties {}

/** Which point of the text is at its place: top, center or bottom, and then left, middle or right. */
type Align = `${"t" | "c" | "b"}${"l" | "m" | "r"}`;

interface Text {
  element: "string" | "string_multiline";
  x: number;
  y: number;
  align: Align;
  font: Font;
  text: string;
}

/** A text that is broken into lines to fit a box. */
interface TextBox {
  element: "text_box";
  x: number;
  y: number;
  w: number;
  h: number;
  align: Align;
  font: Font;
  text: string;
  /** Ends a text that does not fit with "...". */
  stripToDots: boolean;
}

/** A text in a box that Up and Down go through. */
interface TextScroll {
  element: "text_scroll";
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
}

/** One of the three answers at the foot, for the keys Left, OK and Right. */
interface Button {
  element: "button";
  button: "left" | "center" | "right";
  text: string;
}

interface Picture {
  element: "icon";
  x: number;
  y: number;
  iconData: IconData;
}

interface Rectangle {
  element: "rect";
  x: number;
  y: number;
  w: number;
  h: number;
  radius: number;
  fill: boolean;
}

/** `x` and `y` are its middle. */
interface Circle {
  element: "circle";
  x: number;
  y: number;
  radius: number;
  fill: boolean;
}

interface Line {
  element: "line";
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

type Element = Text | TextBox | TextScroll | Button | Picture | Rectangle | Circle | Line;

interface Widget extends ViewOf<Properties, Element> {
  /** A button at the foot was used. */
  readonly button: Contract<{ key: Button["button"]; type: InputType }>;
}

function make(): Widget;

function makeWith(properties: Properties, elements?: readonly Element[]): Widget;
```

## i2c

Chips on two wires: SDA on pin 15, SCL on pin 16.

An address is the one of the data sheet, of 7 bits, shifted by one to the left: 0x68 is written `0x68 << 1`. No chip
answers at an odd one. Times are in milliseconds, and 1 when they are left out. One call gives at most 258 bytes and
reads at most 256.

Told in another place: [`Bytes`](#bytes).

```ts
type Data = readonly number[] | Bytes;

/** Whether a chip answers at this address. */
function isDeviceReady(address: number, timeout?: number): Promise<boolean>;

/** Gives false when no chip took it. */
function write(address: number, data: Data, timeout?: number): Promise<boolean>;

/** Gives undefined when no chip answered. */
function read(address: number, length: number, timeout?: number): Promise<ArrayBuffer | undefined>;

/** Writes, such as the number of a register, and reads without letting go of the wires. */
function writeRead(
  address: number,
  data: Data,
  length: number,
  timeout?: number,
): Promise<ArrayBuffer | undefined>;
```

With `require` the script stands still in `isDeviceReady`, `write`, `read`, `writeRead`.

## math

The numbers of Momentum's scripts. `Math` has all of it, and is there without an import.

```ts
/** Whether they are not further apart than `tolerance`. */
function isEqual(first: number, second: number, tolerance: number): boolean;

function abs(x: number): number;

function acos(x: number): number;

function acosh(x: number): number;

function asin(x: number): number;

function asinh(x: number): number;

function atan(x: number): number;

function atan2(y: number, x: number): number;

function atanh(x: number): number;

function cbrt(x: number): number;

function ceil(x: number): number;

/** How many zeros are before the first one of the 32 bits. */
function clz32(x: number): number;

function cos(x: number): number;

function exp(x: number): number;

function floor(x: number): number;

function log(x: number): number;

function max(first: number, second: number): number;

function min(first: number, second: number): number;

function pow(base: number, exponent: number): number;

/** 0 to 1, and never 1 itself. */
function random(): number;

function sign(x: number): number;

function sin(x: number): number;

function sqrt(x: number): number;

function trunc(x: number): number;

const PI: number;

const E: number;

const EPSILON: number;
```

## notification

Light, sound and vibration. What the person switched off stays off.

```ts
type Color = "red" | "green" | "blue" | "yellow" | "cyan" | "magenta";

/** The signal of the firmware for something that went well. */
function success(): void;

/** The signal of the firmware for something that failed. */
function error(): void;

function blink(color: Color, length: "short" | "long"): void;

/** Up to 5000 ms. Oxiflipper only, feature `notification-custom`. */
function vibrate(milliseconds: number): void;

/** Up to 5000 ms. Oxiflipper only, feature `notification-custom`. */
function tone(hertz: number, milliseconds: number): void;

/** The light of the display. Oxiflipper only, feature `notification-custom`. */
function light(on: boolean): void;
```

## serial

The serial port on the pins.

Told in another place: [`Bytes`](#bytes), [`Contract`](#event_loop).

```ts
/** How each byte is on the wire. Without it: 8 bits, no parity, 1 stop bit. */
type Framing<StopBits extends string = "0.5" | "1" | "1.5" | "2"> = (
  | { dataBits?: "7" | "8"; parity?: "none" | "even" | "odd" }
  | { dataBits: "6"; parity: "even" | "odd" }
  | { dataBits: "9"; parity?: "none" }
) & { stopBits?: StopBits };

/** `usart` is on the pins 13 and 14. Has to come before everything else. */
function setup(port: "usart", baudRate: number, framing?: Framing): void;

/** `lpuart` is on the pins 15 and 16. Has to come before everything else. */
function setup(port: "lpuart", baudRate: number, framing?: Framing<"1" | "2">): void;

/** Gives the port back, so that `setup` can take one again. */
function end(): void;

/** A number is one byte, and a letter goes as UTF-8. */
type Data = string | number | readonly number[] | Bytes;

function write(...data: Data[]): Promise<void>;

/**
 * One letter for each byte, or undefined when nothing came in time. `length` is 512 at most.
 *
 * Here and below, no `timeout` waits for ever. It counts in milliseconds, from the call.
 */
function read(length: number, timeout?: number): Promise<string | undefined>;

function readBytes(length: number, timeout?: number): Promise<ArrayBuffer | undefined>;

/** Up to the end of the line, which is not in the text. */
function readln(timeout?: number): Promise<string | undefined>;

/** Whatever is there, as soon as there is something. */
function readAny(timeout?: number): Promise<string | undefined>;

/**
 * Waits for a text or for bytes, and drops what comes before.
 *
 * Gives the position of the one that came, which is 0 for a single one, or undefined when none came in time.
 */
function expect(
  patterns: string | readonly number[] | readonly string[] | readonly (readonly number[])[],
  timeout?: number,
): Promise<number | undefined>;

/** Something came. Oxiflipper only. */
const data: Contract;
```

With `require` the script stands still in `write`, `read`, `readln`, `readBytes`, `readAny`, `expect`.

## spi

Chips on the bus SPI: MOSI on pin 2, MISO on pin 3, CS on pin 4, SCK on pin 5.

Times are in milliseconds, and 1 when they are left out, beside what the bytes themselves take.

Told in another place: [`Bytes`](#bytes).

```ts
type Data = readonly number[] | Bytes;

interface Settings {
  /** In Hz. The device takes the nearest speed that is not higher. */
  speed?: number;
  /** When the clock rests high (2, 3), and whether the second edge counts (1, 3). */
  mode?: 0 | 1 | 2 | 3;
  /** Whether the pin CS goes down for the chip. */
  select?: boolean;
}

/** Takes the bus. Has to come before everything else. `settings` are Oxiflipper only. */
function acquire(settings?: Settings): Promise<void>;

function release(): void;

function write(data: Data, timeout?: number): Promise<boolean>;

function read(length: number, timeout?: number): Promise<ArrayBuffer | undefined>;

/** Writes and reads at the same time, so as many bytes come back as went out. */
function writeRead(data: Data, timeout?: number): Promise<ArrayBuffer | undefined>;
```

With `require` the script stands still in `acquire`, `write`, `read`, `writeRead`.

## storage

Files and folders of the card. Paths begin with `/ext`.

Told in another place: [`Bytes`](#bytes).

```ts
/** `r` to read, `w` to write, `rw` for both. */
type AccessMode = "r" | "w" | "rw";

/**
 * What to do when the file is there, and when it is not:
 *
 * - `open_existing` opens it, or fails
 * - `open_always` opens it, or makes it
 * - `open_append` is `open_always`, and begins at the end
 * - `create_new` makes it, or fails when it is there
 * - `create_always` makes it, and empties the one that is there
 */
type OpenMode = "open_existing" | "open_always" | "open_append" | "create_new" | "create_always";

/** Seconds since 1970. */
type Timestamp = number;

interface FileInfo {
  /** The name in a list of `readDirectory`, and the whole path from `stat`. */
  path: string;
  /** The whole path. Oxiflipper only. */
  fullPath: string;
  isDirectory: boolean;
  /** In bytes. */
  size: number;
  /** 0 when the card has no date for it. */
  accessTime: Timestamp;
}

interface DirectoryEntry extends FileInfo {
  /** @deprecated The name that Momentum gives to `accessTime` here. */
  timestamp: Timestamp;
}

/** In bytes. */
interface FsInfo {
  totalSpace: number;
  freeSpace: number;
}

interface File {
  isOpen(): boolean;
  /** Where the next read or write is, in bytes from the start. */
  tell(): number;
  size(): number;
  /** Whether it is at the end. */
  eof(): boolean;

  close(): Promise<boolean>;
  /** Gives fewer bytes when the file ends before. `ascii` is one letter for each byte. */
  read(mode: "ascii", bytes: number): Promise<string>;
  read(mode: "binary", bytes: number): Promise<ArrayBuffer>;
  /** Gives how many bytes were written. */
  write(data: string | Bytes): Promise<number>;
  /** Moves from where it is. A negative number goes back. */
  seekRelative(bytes: number): Promise<boolean>;
  seekAbsolute(bytes: number): Promise<boolean>;
  /** Ends the file where it is now. */
  truncate(): Promise<boolean>;
  /** Copies from where this file is to where the other one is. */
  copyTo(target: File, bytes: number): Promise<boolean>;
}

/** Why the last call that failed did so. Oxiflipper only. */
let lastError: string | undefined;

/** Gives undefined when it cannot be opened, and `lastError` says why. */
function openFile(path: string, accessMode: AccessMode, openMode: OpenMode): Promise<File | undefined>;

function fileExists(path: string): Promise<boolean>;

function directoryExists(path: string): Promise<boolean>;

function fileOrDirExists(path: string): Promise<boolean>;

/** Gives true also when the folder was there. */
function makeDirectory(path: string): Promise<boolean>;

function readDirectory(path: string): Promise<DirectoryEntry[] | undefined>;

function stat(path: string): Promise<FileInfo | undefined>;

/** A file, or a folder with nothing in it. What the script did not make itself goes to the trash. */
function remove(path: string): Promise<boolean>;

/** A folder with everything in it. What the script did not make itself goes to the trash. */
function rmrf(path: string): Promise<boolean>;

function rename(from: string, to: string): Promise<boolean>;

/** Gives false when something else is at `to`, and leaves that as it was. */
function copy(from: string, to: string): Promise<boolean>;

/** @param filesystem `/ext` for the card */
function fsInfo(filesystem: string): Promise<FsInfo | undefined>;

/** The name without its ending, with a number after it when the name is taken. */
function nextAvailableFilename(
  folder: string,
  name: string,
  extension: string,
  maxLength: number,
): Promise<string>;

/** Whether both name the same place. Letters in capitals are the same for the card. */
function arePathsEqual(first: string, second: string): boolean;

function isSubpathOf(parent: string, child: string): boolean;

/** Takes an image of a drive. `virtualMount` then shows its files under `/mnt`. */
function virtualInit(path: string): Promise<void>;

function virtualMount(): Promise<void>;

function virtualQuit(): Promise<void>;
```

With `require` the script stands still in `openFile`, `fileExists`, `directoryExists`, `fileOrDirExists`, `makeDirectory`, `readDirectory`, `stat`, `remove`, `rmrf`, `rename`, `copy`, `fsInfo`, `nextAvailableFilename`, `virtualInit`, `virtualMount`, `virtualQuit`.

## subghz

The radio below 1 GHz: remote controls, sensors and the like.

```ts
/** How a signal is on the air: AM or FM, and how wide in kHz. */
type Modulation = "AM650" | "AM270" | "FM238" | "FM476";

interface Settings {
  /** Without it the external radio is used when one answers. An external one that does not is an error. Oxiflipper only. */
  radio?: "internal" | "external";
}

/** Has to come before everything else. It is at 433.92 MHz then, and does nothing. */
function setup(settings?: Settings): Promise<void>;

/** Lets go of the radio, which the end of the script does too. After that it can be set up again. */
function end(): void;

/** Listens. `AM650` when it is left out. Only `getRssi` says what is there. */
function setRx(modulation?: Modulation): void;

function setIdle(): void;

/** Never `TX`: the script waits while it sends, and the radio is `IDLE` after that. */
function getState(): "RX" | "TX" | "IDLE";

/** How strong the air is, in dBm, or undefined when it does not listen. */
function getRssi(): number | undefined;

/** In Hz. After `transmitFile` it is the one of the file. */
function getFrequency(): number;

/** Takes Hz, and gives the frequency that the radio can really have. It must not listen meanwhile. */
function setFrequency(frequency: number): number;

/** Whether the radio in use is a module on the pins. */
function isExternal(): boolean;

/**
 * Sends a `.sub` file, and waits until all of it is out. The page of the script says that it transmits, and OK there is the
 * yes for the whole run: nothing more is asked. Back stops it at once.
 *
 * Gives false when Back stopped it and the script went on after that. It is not sent again by itself. A file that cannot be
 * sent, or not in the region of the device, is an error.
 *
 * @param repeat how many times. Left out or 0, a recording goes once, a known signal 10 times, and one that is different at
 * each press once: CAME Atomo, CAME TWEE, Hormann HSM, Nice FloR-S and Power Smart. The times of a recording are 200 ms apart
 */
function transmitFile(path: string, repeat?: number): Promise<boolean>;
```

With `require` the script stands still in `setup`, `transmitFile`.

## tests

A check that fails throws, which ends a script that does not catch it.

```ts
function fail(message: string): never;

function assert_eq<T>(expected: T, result: T): void;

function assert_float_close(expected: number, result: number, tolerance: number): void;
```

## usbdisk

Shows an image of a drive to a computer, as a USB stick.

Told in another place: [`Contract`](#event_loop).

```ts
/** Makes an empty image. `size` is in bytes, up to 2 GB. */
function createImage(path: string, size: number): Promise<void>;

function start(path: string): Promise<void>;

function stop(): Promise<void>;

/** Whether the computer said that it is done with the drive. */
function wasEjected(): boolean;

/** The computer said that it is done with the drive. Oxiflipper only. */
const ejected: Contract;
```

With `require` the script stands still in `createImage`, `start`, `stop`.

## vgm

How the device is held, by the sensor of the Video Game Module. Angles are in degrees. Without it all is undefined.

```ts
function getPitch(): number | undefined;

function getRoll(): number | undefined;

function getYaw(): number | undefined;

/**
 * Waits until the device turned by `angle`, and gives by how much it did.
 *
 * Gives undefined when it did not within `timeout` milliseconds, which is 3000 when it is left out.
 */
function deltaYaw(angle: number, timeout?: number): Promise<number | undefined>;
```

With `require` the script stands still in `deltaYaw`.

## bytes

```ts
/** Bytes from anywhere: a block, or a list of numbers over one, such as `Uint8Array`. */
type Bytes = ArrayBuffer | ArrayBufferView;
```

## icon-names

The names of the pictures that a script can ask for. The size of most is a part of the name.

`"125_10px"`, `"125khz_14"`, `"ActiveConnection_50x64"`, `"Alarm_47x39"`, `"Apps_10px"`, `"arrow_nano_down"`, `"arrow_nano_up"`, `"ArrowC_1_36x36"`, `"ArrowUpEmpty_14x15"`, `"ArrowUpFilled_14x15"`, `"Auth_62x31"`, `"back_10px"`, `"Background_128x11"`, `"Bad_BLE_48x22"`, `"badusb_10px"`, `"BadUsb_14"`, `"Battery_16x16"`, `"Battery_25x8"`, `"BatteryBody_52x28"`, `"BLE_beacon_7x8"`, `"Ble_connected_15x15"`, `"Ble_disconnected_15x15"`, `"BLE_Pairing_128x64"`, `"blue_19x20"`, `"blue_hover_19x20"`, `"Bluetooth_Connected_16x8"`, `"Bluetooth_Idle_5x8"`, `"brightness_text_40x5"`, `"Button_18x18"`, `"ButtonCenter_7x7"`, `"ButtonDown_7x4"`, `"ButtonLeft_4x7"`, `"ButtonLeftSmall_3x5"`, `"ButtonRight_4x7"`, `"ButtonRightSmall_3x5"`, `"ButtonUp_7x4"`, `"CC_Bluetooth_16x16"`, `"CC_DarkMode_16x16"`, `"CC_LefthandedMode_16x16"`, `"CC_Lock_16x16"`, `"CC_Momentum_16x16"`, `"CC_Settings_16x16"`, `"celsius_24x23"`, `"celsius_hover_24x23"`, `"ch_down_24x21"`, `"ch_down_hover_24x21"`, `"ch_text_31x34"`, `"ch_up_24x21"`, `"ch_up_hover_24x21"`, `"Charging_lightning_9x10"`, `"Charging_lightning_mask_9x10"`, `"check_big_20x17"`, `"Circles_47x47"`, `"Clock_18x18"`, `"color_text_24x5"`, `"Connect_me_62x31"`, `"Connected_62x31"`, `"cool_30x51"`, `"Cos_9x7"`, `"dir_10px"`, `"dolph_cry_49x54"`, `"DolphinDone_80x58"`, `"DolphinMafia_119x62"`, `"DolphinReadingSuccess_59x63"`, `"DolphinSaved_92x58"`, `"DolphinSuccess_91x55"`, `"DolphinWait_59x54"`, `"Drive_112x35"`, `"dry_19x20"`, `"dry_hover_19x20"`, `"dry_text_15x5"`, `"Dynamic_9x7"`, `"eject_19x20"`, `"eject_hover_19x20"`, `"eject_text_19x5"`, `"Error_18x18"`, `"Error_62x31"`, `"EviSmile1_18x21"`, `"EviSmile2_18x21"`, `"EviWaiting1_18x21"`, `"EviWaiting2_18x21"`, `"exit_19x20"`, `"exit_hover_19x20"`, `"exit_text_18x5"`, `"Exp_module_connected_12x8"`, `"FaceCharging_29x14"`, `"FaceConfused_29x14"`, `"FaceNopower_29x14"`, `"FaceNormal_29x14"`, `"fahren_24x23"`, `"fahren_hover_24x23"`, `"fast_backward_19x20"`, `"fast_backward_hover_19x20"`, `"fast_backward_text_19x6"`, `"fast_f_19x20"`, `"fast_f_hover_19x20"`, `"fast_f_text_19x6"`, `"file_10px"`, `"Fishing_123x52"`, `"floppydisk_10px"`, `"GPIO_14"`, `"green_19x20"`, `"green_hover_19x20"`, `"Hashmark_7x7"`, `"Health_16x16"`, `"heat_30x51"`, `"Hidden_window_9x8"`, `"ibutt_10px"`, `"iButton_14"`, `"iButtonDolphinVerySuccess_92x55"`, `"iButtonKey_49x44"`, `"Infrared_14"`, `"InfraredArrowDown_4x8"`, `"InfraredArrowUp_4x8"`, `"InfraredLearnShort_128x31"`, `"input_19x20"`, `"input_hover_19x20"`, `"input_text_24x5"`, `"ir_10px"`, `"ir_scope_10px"`, `"js_script_10px"`, `"KeyBackspace_17x11"`, `"KeyBackspaceSelected_17x11"`, `"keyboard_10px"`, `"Keychain_39x36"`, `"KeyKeyboard_10x11"`, `"KeyKeyboardSelected_10x11"`, `"KeySave_22x11"`, `"KeySaveBlocked_22x11"`, `"KeySaveBlockedSelected_22x11"`, `"KeySaveSelected_22x11"`, `"KeySign_21x11"`, `"KeySignSelected_21x11"`, `"Left_mouse_icon_9x9"`, `"Levelup_128x64"`, `"loading_10px"`, `"Loading_24"`, `"LoadingHourglass_24x24"`, `"Lock_7x8"`, `"Lockscreen"`, `"mag_card_10px"`, `"max_24x23"`, `"max_hover_24x23"`, `"menu_text_20x5"`, `"MHz_25x11"`, `"minus_19x20"`, `"minus_hover_19x20"`, `"mode_19x20"`, `"mode_hover_19x20"`, `"mode_text_20x5"`, `"Modern_reader_18x34"`, `"Momentum_14"`, `"More_data_placeholder_5x7"`, `"Move_flipper_26x39"`, `"music_10px"`, `"mute_19x20"`, `"mute_hover_19x20"`, `"mute_text_19x5"`, `"Muted_8x8"`, `"next_19x20"`, `"next_hover_19x20"`, `"next_text_19x6"`, `"Nfc_10px"`, `"NFC_14"`, `"NFC_dolphin_emulation_51x64"`, `"NFC_manual_60x50"`, `"off_19x20"`, `"off_hover_19x20"`, `"off_text_12x5"`, `"ok_19x20"`, `"Ok_btn_9x9"`, `"Ok_btn_pressed_13x13"`, `"ok_hover_19x20"`, `"ok_text_19x5"`, `"on_text_9x5"`, `"passport_128x64"`, `"passport_bad_46x49"`, `"passport_happy_46x49"`, `"passport_okay_46x49"`, `"pause_19x20"`, `"pause_hover_19x20"`, `"pause_text_23x5"`, `"Percent_10x14"`, `"Pin_arrow_up_7x9"`, `"Pin_attention_dpad_29x29"`, `"Pin_back_arrow_10x8"`, `"Pin_pointer_5x3"`, `"Pin_star_7x7"`, `"play_19x20"`, `"play_hover_19x20"`, `"play_text_19x5"`, `"Plugins_14"`, `"plus_19x20"`, `"plus_hover_19x20"`, `"power_19x20"`, `"power_hover_19x20"`, `"power_text_24x5"`, `"Pressed_Button_13x13"`, `"prev_19x20"`, `"prev_hover_19x20"`, `"prev_text_19x5"`, `"Quest_7x8"`, `"Raw_9x7"`, `"red_19x20"`, `"red_hover_19x20"`, `"Release_arrow_18x15"`, `"RFIDDolphinReceive_97x61"`, `"RFIDDolphinSend_97x61"`, `"RFIDSmallChip_14x14"`, `"Right_mouse_icon_9x9"`, `"rotate_19x20"`, `"rotate_hover_19x20"`, `"rotate_text_24x5"`, `"Round_loader_8x8"`, `"Rpc_active_7x8"`, `"Sats_6x9"`, `"Scanning_123x52"`, `"SDcardMounted_11x8"`, `"SDQuestion_35x43"`, `"search_10px"`, `"settings_10px"`, `"Settings_14"`, `"SmallArrowDown_3x5"`, `"SmallArrowUp_3x5"`, `"Smile_18x18"`, `"Space_65x18"`, `"speed_text_30x30"`, `"Static_9x7"`, `"stop_19x20"`, `"stop_hover_19x20"`, `"stop_text_19x5"`, `"sub1_10px"`, `"Sub1ghz_14"`, `"subplaylist_10px"`, `"subrem_10px"`, `"subtitle_19x20"`, `"subtitle_hover_19x20"`, `"subtitle_text_19x5"`, `"Temperature_16x16"`, `"timer_19x20"`, `"timer_hover_19x20"`, `"timer_text_23x5"`, `"u2f_10px"`, `"U2F_14"`, `"unknown_10px"`, `"Unlock_7x8"`, `"Unplug_bg_bottom_128x10"`, `"Unplug_bg_top_128x14"`, `"update_10px"`, `"UsbTree_48x22"`, `"vol_ac_text_30x30"`, `"vol_tv_text_29x34"`, `"voldown_24x21"`, `"voldown_hover_24x21"`, `"Voldwn_6x6"`, `"Voltage_16x16"`, `"volup_24x21"`, `"Volup_8x6"`, `"volup_hover_24x21"`, `"WarningDolphin_45x42"`, `"WarningDolphinFlip_45x42"`, `"white_19x20"`, `"white_hover_19x20"`, `"xremote_10px"`
