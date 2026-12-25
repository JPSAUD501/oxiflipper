// SPDX-License-Identifier: GPL-3.0-only
export const SIDES = Object.freeze({ square: 4, triangle: 3 });
export let changes = 0;
export function change() {
  changes += 1;
}
