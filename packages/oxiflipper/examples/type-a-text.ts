// Types a greeting on the computer at the other end of the cable, after a yes on the device.

import * as badusb from "oxiflipper/badusb";
import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as dialog from "oxiflipper/gui/dialog";
import * as notification from "oxiflipper/notification";

const question = dialog.makeWith({
  header: "Type a greeting?",
  text: "Open an editor on the computer first",
  center: "Type",
});

await badusb.setup({ mfrName: "Oxiflipper", prodName: "Keyboard" });

eventLoop.subscribe(question.input, async () => {
  if (!badusb.isConnected()) {
    notification.error();
    return;
  }
  await badusb.println("Hello from a Flipper", 20);
  await badusb.press("CTRL", "s");
  notification.success();
});
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(question);
await eventLoop.run();
await badusb.quit();
