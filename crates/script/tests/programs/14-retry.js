// SPDX-License-Identifier: GPL-3.0-only
// Tries again with a pause that grows, and gives up with the reason.
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

class GaveUp extends Error {
  name = "GaveUp";
  constructor(tries, options) {
    super(`after ${tries} tries`, options);
  }
}

const retry = async (work, { tries = 3, pause = 1 } = {}) => {
  let cause;
  for (let turn = 1; turn <= tries; turn++, pause *= 2) {
    try {
      return await work(turn);
    } catch (error) {
      cause = error;
      console.log(`try ${turn}: ${error.message}, waiting ${pause}`);
      await sleep(pause);
    }
  }
  throw new GaveUp(tries, { cause });
};

const flaky = fine => async turn => {
  if (turn < fine) throw new RangeError(`busy ${turn}`);
  return `fine at ${turn}`;
};
console.log(await retry(flaky(3)));
try {
  await retry(flaky(9), { tries: 2 });
} catch (error) {
  console.log(String(error), error.cause instanceof RangeError, error.cause.message, error instanceof GaveUp);
}
