// SPDX-License-Identifier: GPL-3.0-only
// Somebody who tells others that something happened.
class Emitter {
  #calls = new Map();
  on(name, call) {
    this.#calls.set(name, [...(this.#calls.get(name) ?? []), call]);
    return this;
  }
  once(name, call) {
    const wrapped = (...values) => {
      this.off(name, wrapped);
      call(...values);
    };
    return this.on(name, wrapped);
  }
  off(name, call) {
    this.#calls.set(name, this.#calls.get(name)?.filter(other => other !== call) ?? []);
  }
  emit(name, ...values) {
    const calls = this.#calls.get(name) ?? [];
    for (const call of calls) call.apply(this, values);
    return calls.length > 0;
  }
}

const bus = new Emitter();
bus.on("key", key => console.log("key", key)).once("key", function (key) {
  console.log("only", key, this === bus);
});
console.log(bus.emit("key", "ok"), bus.emit("key", "back"), bus.emit("nothing"));
