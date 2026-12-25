checkSdkCompatibility(1, 0);
let exports = {};
"use strict";

// dist/index.js
Object.defineProperty(exports, "__esModule", { value: true });
var eventLoop = require("@flipperdevices/fz-sdk/event_loop");
var gui = require("@flipperdevices/fz-sdk/gui");
var dialog = require("@flipperdevices/fz-sdk/gui/dialog");
var views = {
  dialog: dialog.makeWith({
    header: "Hello from <app_name>",
    text: "Check out index.ts and\nchange something :)",
    center: "Gonna do that!"
  })
};
eventLoop.subscribe(views.dialog.input, function(_sub, button, eventLoop2) {
  if (button === "center")
    eventLoop2.stop();
}, eventLoop);
eventLoop.subscribe(gui.viewDispatcher.navigation, function(_sub, _item, eventLoop2) {
  eventLoop2.stop();
}, eventLoop);
gui.viewDispatcher.switchTo(views.dialog);
eventLoop.run();
