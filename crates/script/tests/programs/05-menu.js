// SPDX-License-Identifier: GPL-3.0-only
// A menu with something to do behind each entry.
import ui, { list, show } from "oxiflipper/ui";

const actions = {
  About: () => show("Made by hand", "v1.0"),
  async Count() {
    for (let i = 3; i > 0; i--) await show(i);
    ui.notify("success");
  },
  Leave: null,
};

let action;
do {
  const { text } = await list("Menu", Object.keys(actions));
  action = actions[text];
  await action?.();
} while (action);
