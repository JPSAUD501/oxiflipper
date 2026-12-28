/*
 * The names that every script has on the device, as in Momentum.
 */

/** Writes the values on the page of the script, with a space between them. */
declare function print(...values: unknown[]): void;

/** Stands still for this long. Nothing else of the script runs meanwhile: `setTimeout` is for that. */
declare function delay(milliseconds: number): void;

/** Ends the script with this message. Nothing can catch it. */
declare function die(message: string): never;

/** The text of one byte, 0 to 255. Above 127 it is a raw byte: the letter `é` is `"é"`, and not `chr(233)`. */
declare function chr(byte: number): string;

/** Collects the memory that nothing uses. The device does it by itself when it needs to. */
declare function gc(full?: boolean): void;

/**
 * Runs another script, once for each path, and gives the value of its last statement.
 *
 * With `scope` it runs each time, and its names go into that object. For a file with `import` or `export`, use
 * `import`.
 */
declare function load(path: string, scope?: object): unknown;

/** The names at the top of all scripts that run. */
declare var global: { [name: string]: unknown };

/** The folder of this file. */
declare const __dirname: string;
/** The path of this file. */
declare const __filename: string;

type OldModules = {
  badusb: typeof import("./old/badusb.js");
  blebeacon: typeof import("./old/blebeacon.js");
  event_loop: typeof import("./old/event_loop.js");
  flipper: typeof import("./modules/flipper.js");
  gpio: typeof import("./modules/gpio.js");
  gui: typeof import("./modules/gui.js");
  "gui/button_menu": typeof import("./modules/gui/button_menu.js");
  "gui/button_panel": typeof import("./modules/gui/button_panel.js");
  "gui/byte_input": typeof import("./modules/gui/byte_input.js");
  "gui/dialog": typeof import("./modules/gui/dialog.js");
  "gui/empty_screen": typeof import("./modules/gui/empty_screen.js");
  "gui/file_picker": typeof import("./old/gui/file_picker.js");
  "gui/icon": typeof import("./old/gui/icon.js");
  "gui/loading": typeof import("./modules/gui/loading.js");
  "gui/menu": typeof import("./modules/gui/menu.js");
  "gui/number_input": typeof import("./modules/gui/number_input.js");
  "gui/popup": typeof import("./modules/gui/popup.js");
  "gui/submenu": typeof import("./modules/gui/submenu.js");
  "gui/text_box": typeof import("./modules/gui/text_box.js");
  "gui/text_input": typeof import("./modules/gui/text_input.js");
  "gui/vi_list": typeof import("./modules/gui/vi_list.js");
  "gui/widget": typeof import("./modules/gui/widget.js");
  i2c: typeof import("./old/i2c.js");
  math: typeof import("./modules/math.js");
  notification: typeof import("./modules/notification.js");
  serial: typeof import("./old/serial.js");
  spi: typeof import("./old/spi.js");
  storage: typeof import("./old/storage.js");
  subghz: typeof import("./old/subghz.js");
  tests: typeof import("./modules/tests.js");
  usbdisk: typeof import("./old/usbdisk.js");
  vgm: typeof import("./old/vgm.js");
};

type OldPrefix = "@next-flip/fz-sdk-mntm/" | "@flipperdevices/fz-sdk/";

/**
 * Gives a module of the firmware, by the name that Momentum has for it.
 *
 * In these the script stands still until a call is done. `import * as gui from "oxiflipper/gui"` gives the new form,
 * where what takes time gives a promise.
 */
declare function require<Name extends keyof OldModules>(name: Name): OldModules[Name];
declare function require<Name extends keyof OldModules>(name: `${OldPrefix}${Name}`): OldModules[Name];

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
declare function sdkCompatibilityStatus(
  major: number,
  minor: number,
): "compatible" | "firmwareTooOld" | "firmwareTooNew";
declare function isSdkCompatible(major: number, minor: number): boolean;
/** Asks the person whether to go on when the version does not fit. */
declare function checkSdkCompatibility(major: number, minor: number): void;
/** Whether the firmware has all of these. */
declare function doesSdkSupport(features: readonly SdkFeature[]): boolean;
/** Asks the person whether to go on when the firmware does not have all of these. */
declare function checkSdkFeatures(features: readonly SdkFeature[]): void;
