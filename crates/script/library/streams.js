// SPDX-License-Identifier: GPL-3.0-only
// `async` generators and `for await`, which stand on `promises.js`. The engine itself calls these functions, as those of
// `iteration.js`.
var openAsync, stepAsync, result, closeAsync, quitAsync, ask;

function openAsync(value) {
  const method = value?.[Symbol.asyncIterator];
  if (method == null) return [new FromSync(value), FromSync.prototype.next, true];
  const iterator = object(method.call(value));
  return [iterator, iterator.next, true];
}

function stepAsync(record) {
  return record[1].call(record[0]);
}

function result(given) {
  return object(given).done ? $end : given.value;
}

// What there is to wait for, or `$end`.
function closeAsync(record) {
  const method = record[0].return;
  return method == null ? $end : method.call(record[0]);
}

// The same after an error, which counts more than one here.
function quitAsync(record) {
  try {
    return closeAsync(record);
  } catch {
    return $end;
  }
}

// `next`, `throw` and `return` of an `async` generator.
function ask(body, mode, value) {
  const promise = fresh();
  if ($state(body) === undefined) fail(promise, new TypeError("it is not an async generator"));
  else request(body, { mode, value, promise });
  return promise;
}

// What a body is asked, and where it stands, as the machine has them.
const NEXT = 0;
const THROW = 1;
const RETURN = 2;
const OVER = 0;
const START = 1;
const YIELDS = 3;
const DELEGATES = 4;

// These are functions of `promises.js`, by their places in `Help`.
const fresh = $help(23);
const resolve = $help(24);
const fail = $help(25);
const wait = $help(26);

const isObject = (value) => (typeof value === "object" ? value !== null : typeof value === "function");
const wrong = (what) => {
  throw new TypeError(what);
};
const object = (value) => (isObject(value) ? value : wrong("an iterator gave what is not an object"));

let request;

// A `for await` over something that has only a plain iterator.
class FromSync {
  #iterator;
  #next;

  constructor(value) {
    const method = value?.[Symbol.iterator];
    if (typeof method !== "function") wrong(`${value === null ? value : typeof value} is not iterable`);
    this.#iterator = object(method.call(value));
    this.#next = this.#iterator.next;
  }

  #go(method, values, closes) {
    const promise = fresh();
    try {
      const given = object(method.call(this.#iterator, ...values));
      const done = !!given.done;
      const no = (error) => {
        if (closes && !done) quitAsync([this.#iterator]);
        fail(promise, error);
      };
      wait(given.value, (value) => resolve(promise, { value, done }), no);
    } catch (error) {
      fail(promise, error);
    }
    return promise;
  }

  next(...values) {
    return this.#go(this.#next, values, true);
  }

  return(...values) {
    const method = this.#iterator.return;
    if (method == null) {
      const promise = fresh();
      resolve(promise, { value: values[0], done: true });
      return promise;
    }
    return this.#go(method, values, false);
  }

  throw(...values) {
    const lacks = () => {
      const closed = closeAsync([this.#iterator]);
      if (closed !== $end) object(closed);
      wrong("the iterator has no throw");
    };
    return this.#go(this.#iterator.throw ?? lacks, values, true);
  }
}

// What an `async` generator was asked, one after the other. It is beside the generator, which this class takes for what it
// makes, so that its fields go there.
class Requests extends (function (body) {
  return body;
}) {
  #all = [];
  // The iterator of the `yield*` that it stands at.
  #inner;

  static {
    request = (body, one) => {
      if (!(#all in body)) new Requests(body);
      body.#all.push(one);
      if (body.#all.length === 1) next(body);
    };

    // What the first one comes to. Then it is the turn of the one after it.
    const answer = (body, act, value) => {
      act(body.#all.splice(0, 1)[0].promise, value);
      if (body.#all.length > 0) next(body);
    };
    const give = (body, value, done) => answer(body, resolve, { value, done });

    const next = (body) => {
      const { mode, value } = body.#all[0];
      const state = $state(body);
      const go = body.#inner ? relay : run;
      const isNew = state === START && mode !== NEXT;
      if (isNew) $resume(body, undefined, RETURN);
      if (isNew || state === OVER) {
        if (mode === NEXT) give(body, undefined, true);
        else if (mode === THROW) answer(body, fail, value);
        else wait(value, (value) => give(body, value, true), (error) => answer(body, fail, error));
      } else if (mode === RETURN) wait(value, (value) => go(body, value, RETURN), (error) => go(body, error, THROW));
      else go(body, value, mode);
    };

    const run = (body, value, mode) => {
      try {
        value = $resume(body, value, mode);
      } catch (error) {
        return answer(body, fail, error);
      }
      const state = $state(body);
      if (state === OVER || state === YIELDS) give(body, value, state === OVER);
      else if (state === DELEGATES) {
        try {
          body.#inner = openAsync(value);
        } catch (error) {
          return run(body, error, THROW);
        }
        relay(body, undefined, NEXT);
      } else wait(value, (value) => run(body, value, NEXT), (error) => run(body, error, THROW));
    };

    // `yield*`: hands on what the outer one was asked.
    const relay = (body, value, mode) => {
      const inner = body.#inner;
      const iterator = inner[0];
      const leave = (value, mode) => {
        body.#inner = undefined;
        run(body, value, mode);
      };
      const no = (error) => leave(error, THROW);
      try {
        const method = mode === THROW ? iterator.throw : mode === RETURN ? iterator.return : inner[1];
        if (method == null && mode === RETURN) return wait(value, (value) => leave(value, RETURN), no);
        if (method == null && mode === THROW) {
          const lacks = () => no(new TypeError("the iterator has no throw"));
          const closing = closeAsync(inner);
          return closing === $end ? lacks() : wait(closing, lacks, no);
        }
        value = method.call(iterator, value);
      } catch (error) {
        return no(error);
      }
      const yes = (given) => {
        let done, value;
        try {
          done = object(given).done;
          value = given.value;
        } catch (error) {
          return no(error);
        }
        if (done) leave(value, mode === RETURN ? RETURN : NEXT);
        else give(body, value, false);
      };
      wait(value, yes, no);
    };
  }
}
