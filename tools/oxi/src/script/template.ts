// `oxi script start`, in this folder, puts it on the Flipper and runs it.

const eventLoop = require("event_loop");
const gui = require("gui");
const dialog = require("gui/dialog");

const hello = dialog.makeWith({
  header: "My script",
  text: "Change its file here,\nand start it again",
  center: "OK",
});

// The button ends it, and so does Back.
eventLoop.subscribe(hello.input, () => eventLoop.stop());
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(hello);
eventLoop.run();
