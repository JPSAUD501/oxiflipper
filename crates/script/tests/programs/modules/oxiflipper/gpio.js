// SPDX-License-Identifier: GPL-3.0-only
// Made-up pins: a button that is pressed twice, and a voltage.

const levels = [0, 0, 1, 1, 0, 1, 0];

export class Pin extends emitting() {
  #at = 0;
  constructor(name, { mode = "in" } = {}) {
    super();
    this.name = name;
    this.mode = mode;
  }
  read() {
    return levels[this.#at++ % levels.length];
  }
  write(level) {
    if (this.mode !== "out") throw new TypeError(`${this.name} is for reading`);
    this.emit("change", level);
  }
  volts() {
    return 1.65 + levels[this.#at++ % levels.length] / 8;
  }
}

function emitting() {
  return class {
    #calls = {};
    on(name, call) {
      (this.#calls[name] ??= []).push(call);
      return () => (this.#calls[name] = this.#calls[name].filter(other => other !== call));
    }
    emit(name, ...values) {
      this.#calls[name]?.forEach(call => call(...values));
    }
  };
}
