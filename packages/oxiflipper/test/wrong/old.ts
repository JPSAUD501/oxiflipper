// Mistakes with the names that Momentum has for the modules, where a call stands still.

import * as filePicker from "gui/file_picker";
import * as icon from "@next-flip/fz-sdk-mntm/gui/icon";
import * as storage from "@flipperdevices/fz-sdk/storage";
import "@next-flip/fz-sdk-mntm/nfc"; // error 2307
import nfc = require("nfc"); // error 2307

const path: string = filePicker.pickFile("/ext", ".txt"); // error 2322
storage.fileExists("/ext/a.txt").then(print); // error 2339
storage.openFile("/ext/a.txt", "r", "open_existing").size(); // error 2532
icon.loadFxbm("/ext/a.fxbm").then(print); // error 2339

require("nfc"); // error 2769
require("oxiflipper/gui"); // error 2769
require("./other.js"); // error 2769
require("gui/dialog").makeWith({ title: "The name is header" }); // error 2353
require("@next-flip/fz-sdk-mntm/serial").read("4"); // error 2345
