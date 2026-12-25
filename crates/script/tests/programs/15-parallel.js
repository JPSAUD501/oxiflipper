// SPDX-License-Identifier: GPL-3.0-only
// Several things at once, but never more than two.
const wait = (ms, value) => new Promise(resolve => setTimeout(resolve, ms, value));

const limit = async (tasks, most) => {
  const results = [];
  let next = 0;
  let running = 0;
  let peak = 0;
  const worker = async () => {
    while (next < tasks.length) {
      const index = next++;
      peak = Math.max(peak, ++running);
      results[index] = await tasks[index]();
      running--;
    }
  };
  await Promise.all(Array.from({ length: most }, worker));
  return { results, peak };
};

const { results, peak } = await limit([20, 5, 5, 5].map((ms, i) => () => wait(ms, `${i}:${ms}`)), 2);
console.log(results.join(), peak);
const outcome = await Promise.allSettled([wait(1, "a"), Promise.reject(new Error("b")), "c"]);
console.log(outcome.map(({ status, value, reason }) => `${status} ${value ?? reason.message}`).join("; "));
