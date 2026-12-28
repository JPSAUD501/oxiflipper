// SPDX-License-Identifier: GPL-3.0-only
// A clock that counts down, and can be stopped.
const countdown = (seconds, { signal, onTick } = {}) =>
  new Promise((resolve, reject) => {
    const id = setInterval(() => {
      onTick?.(--seconds);
      if (seconds === 0) finish(resolve, "time is up");
    }, 5);
    const finish = (settle, value) => {
      clearInterval(id);
      settle(value);
    };
    signal?.then(() => finish(reject, new Error("stopped")));
  });

console.log(await countdown(3, { onTick: left => console.log(left) }));
const stop = new Promise(resolve => setTimeout(resolve, 12));
await countdown(100, { signal: stop }).catch(({ message }) => console.log(message));
