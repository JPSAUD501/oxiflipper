// SPDX-License-Identifier: GPL-3.0-only
// What the scripts of ours expect from the device, for Node and for QuickJS.

const write = typeof std === "undefined" ? text => process.stdout.write(text) : text => std.out.puts(text);
globalThis.print = (...values) => void write(values.map(String).join(" ") + "\n");
for (const level of ["log", "info", "warn", "error", "debug"]) console[level] = print;
globalThis.require = name => ({ name });
globalThis.module = { exports: {} };

// The timers of QuickJS give no arguments, and it has no interval.
if (typeof os !== "undefined") {
  let last = 0;
  const running = new Map();
  const start = (call, time, isAgain, values) => {
    const id = ++last;
    const run = () => {
      if (isAgain) running.set(id, os.setTimeout(run, time));
      else running.delete(id);
      call(...values);
    };
    running.set(id, os.setTimeout(run, time));
    return id;
  };
  globalThis.setTimeout = (call, time = 0, ...values) => start(call, time, false, values);
  globalThis.setInterval = (call, time = 0, ...values) => start(call, time, true, values);
  globalThis.clearTimeout = globalThis.clearInterval = id => {
    if (!running.has(id)) return;
    os.clearTimeout(running.get(id));
    running.delete(id);
  };
}
