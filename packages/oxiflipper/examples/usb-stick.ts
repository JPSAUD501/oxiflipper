// Is a USB stick of 8 MB for the computer, until the computer ejects it.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as loading from "oxiflipper/gui/loading";
import * as popup from "oxiflipper/gui/popup";
import * as storage from "oxiflipper/storage";
import * as usbdisk from "oxiflipper/usbdisk";

const image = "/ext/apps_data/mass_storage/script.img";

if (!(await storage.fileExists(image))) {
  gui.viewDispatcher.switchTo(loading.make());
  await usbdisk.createImage(image, 8 * 1024 * 1024);
}

await usbdisk.start(image);
gui.viewDispatcher.switchTo(popup.makeWith({ header: "USB stick", text: "Eject it on the computer\nwhen you are done" }));

eventLoop.subscribe(usbdisk.ejected, () => eventLoop.stop());
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());
await eventLoop.run();
await usbdisk.stop();
