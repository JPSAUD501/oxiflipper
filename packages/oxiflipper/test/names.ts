/**
 * What each module gives, until the bindings of the engine have tables of their own to compare with.
 *
 * `momentum` has the names of its C code, and `ours` what only this firmware has. A call in `waits` stands still in the
 * modules with Momentum's names, and gives a promise in `oxiflipper/...`.
 */
export interface Names {
  momentum: string;
  ours?: string;
  waits?: string;
}

/** The names of a module, and those of each kind of object that it gives. */
export type Module = { exports: Names } & Record<string, Names>;

const make = { momentum: "make makeWith" };

export const modules: Record<string, Module> = {
  badusb: {
    exports: {
      momentum: "setup quit isConnected press hold release print println altPrint altPrintln",
      ours: "move click scroll media",
      waits: "setup quit press hold release print println altPrint altPrintln move click scroll media",
    },
    Settings: { momentum: "vid pid mfrName prodName layoutPath", ours: "by" },
  },
  blebeacon: {
    exports: { momentum: "isActive setConfig setData start stop keepAlive", waits: "start stop" },
  },
  event_loop: {
    exports: { momentum: "subscribe run stop timer queue", waits: "run" },
    Subscription: { momentum: "cancel" },
    Queue: { momentum: "input send" },
  },
  flipper: {
    exports: { momentum: "getModel getName getBatteryCharge firmwareVendor jsSdkVersion", ours: "firmwareName" },
  },
  gpio: {
    exports: { momentum: "get" },
    Pin: {
      momentum: "init write read readAnalog interrupt isPwmSupported pwmWrite isPwmRunning pwmStop",
    },
    Mode: { momentum: "direction outMode inMode edge pull" },
  },
  gui: {
    exports: { momentum: "viewDispatcher" },
    ViewDispatcher: { momentum: "custom navigation currentView switchTo sendCustom sendTo" },
    ViewOf: { momentum: "set addChild resetChildren setChildren" },
  },
  "gui/button_menu": {
    exports: make,
    Properties: { momentum: "header" },
    Button: { momentum: "type label" },
    ButtonMenu: { momentum: "input set addChild resetChildren setChildren" },
  },
  "gui/button_panel": {
    exports: make,
    Properties: { momentum: "matrixSizeX matrixSizeY" },
    Part: { momentum: "type x y matrixX matrixY icon iconSelected font text" },
    ButtonPanel: { momentum: "input set addChild resetChildren setChildren" },
  },
  "gui/byte_input": {
    exports: make,
    Properties: { momentum: "header length defaultData" },
    ByteInput: { momentum: "input set" },
  },
  "gui/dialog": {
    exports: make,
    Properties: { momentum: "header text left center right", ours: "icon" },
    Dialog: { momentum: "input set" },
  },
  "gui/empty_screen": { exports: make, Properties: { momentum: "" }, EmptyScreen: { momentum: "set" } },
  "gui/file_picker": { exports: { momentum: "pickFile", waits: "pickFile" } },
  "gui/icon": { exports: { momentum: "getBuiltin loadFxbm", waits: "loadFxbm" } },
  "gui/loading": { exports: make, Properties: { momentum: "" }, Loading: { momentum: "set" } },
  "gui/menu": {
    exports: make,
    Properties: { momentum: "" },
    Row: { momentum: "icon label" },
    Menu: { momentum: "chosen set addChild resetChildren setChildren" },
  },
  "gui/number_input": {
    exports: make,
    Properties: { momentum: "header minValue maxValue defaultValue" },
    NumberInput: { momentum: "input set" },
  },
  "gui/popup": {
    exports: make,
    Properties: { momentum: "header text timeout", ours: "icon" },
    Popup: { momentum: "timeout set" },
  },
  "gui/submenu": {
    exports: make,
    Properties: { momentum: "header", ours: "items" },
    Submenu: { momentum: "chosen set addChild resetChildren setChildren" },
  },
  "gui/text_box": {
    exports: make,
    Properties: { momentum: "text font focus" },
    TextBox: { momentum: "set" },
  },
  "gui/text_input": {
    exports: make,
    Properties: { momentum: "header minLength maxLength defaultText defaultTextClear illegalSymbols" },
    TextInput: { momentum: "input set" },
  },
  "gui/vi_list": {
    exports: make,
    Properties: { momentum: "" },
    Setting: { momentum: "label variants defaultSelected" },
    SettingsList: { momentum: "valueUpdate set addChild resetChildren setChildren" },
  },
  "gui/widget": {
    exports: make,
    Properties: { momentum: "" },
    Element: {
      momentum: "element x y w h x1 y1 x2 y2 align font text stripToDots button iconData radius fill",
    },
    Widget: { momentum: "button set addChild resetChildren setChildren" },
  },
  i2c: {
    exports: { momentum: "isDeviceReady write read writeRead", waits: "isDeviceReady write read writeRead" },
    Options: { momentum: "", ours: "speed" },
  },
  math: {
    exports: {
      momentum:
        "isEqual abs acos acosh asin asinh atan atan2 atanh cbrt ceil clz32 cos exp floor log max min pow random " +
        "sign sin sqrt trunc PI E EPSILON",
    },
  },
  notification: { exports: { momentum: "success error blink", ours: "vibrate tone light" } },
  serial: {
    exports: {
      momentum: "setup end write read readln readBytes readAny expect",
      ours: "data",
      waits: "write read readln readBytes readAny expect",
    },
    Framing: { momentum: "dataBits parity stopBits" },
  },
  spi: {
    exports: { momentum: "acquire release write read writeRead", waits: "acquire write read writeRead" },
    Settings: { momentum: "", ours: "speed mode select" },
  },
  storage: {
    exports: {
      momentum:
        "openFile fileExists directoryExists fileOrDirExists makeDirectory readDirectory stat remove rmrf rename " +
        "copy fsInfo nextAvailableFilename arePathsEqual isSubpathOf virtualInit virtualMount virtualQuit",
      ours: "lastError",
      waits:
        "openFile fileExists directoryExists fileOrDirExists makeDirectory readDirectory stat remove rmrf rename " +
        "copy fsInfo nextAvailableFilename virtualInit virtualMount virtualQuit",
    },
    File: {
      momentum: "isOpen tell size eof close read write seekRelative seekAbsolute truncate copyTo",
      waits: "close read write seekRelative seekAbsolute truncate copyTo",
    },
    DirectoryEntry: { momentum: "path isDirectory size timestamp accessTime", ours: "fullPath" },
    FsInfo: { momentum: "totalSpace freeSpace" },
  },
  subghz: {
    exports: {
      momentum: "setup end setRx setIdle getRssi getState getFrequency setFrequency isExternal transmitFile",
      waits: "setup transmitFile",
    },
    Settings: { momentum: "", ours: "radio" },
  },
  tests: { exports: { momentum: "fail assert_eq assert_float_close" } },
  usbdisk: {
    exports: { momentum: "createImage start stop wasEjected", ours: "ejected", waits: "createImage start stop" },
  },
  vgm: { exports: { momentum: "getPitch getRoll getYaw deltaYaw", waits: "deltaYaw" } },
};

export const list = (names: string | undefined): string[] => names?.split(" ").filter((name) => name !== "") ?? [];
