// SPDX-License-Identifier: GPL-3.0-only
// Promises, and what runs the `async` functions: such a function is a body that stands still at each `await`, and goes on
// when `$resume` is called with what came. The engine itself calls these functions, as those of `iteration.js`.
var openAsync, stepAsync, result, closeAsync, quitAsync, launch, top, ask, promised, settled;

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

// The call of an `async` function.
function launch(body) {
  const promise = new Promise($end);
  drive(body, undefined, NEXT, promise);
  return promise;
}

// The same for a file that waits at its top, up to where the host hears that it is done. An error there ends the script.
function top(body, value, id) {
  if ($state(body) === OVER) $give(id, value);
  else {
    const yes = (value) => top(body, $resume(body, value, NEXT), id);
    wait(value, yes, (error) => top(body, $resume(body, error, THROW), id));
  }
}

// `next`, `throw` and `return` of an `async` generator.
function ask(body, mode, value) {
  const promise = new Promise($end);
  if ($state(body) === undefined) fail(promise, new TypeError("it is not an async generator"));
  else request(body, { mode, value, promise });
  return promise;
}

// The host answers a call later.
function promised(id) {
  return (owed[id] = new Promise($end));
}

function settled(id, value, isWrong) {
  const promise = owed[id];
  delete owed[id];
  if (promise) (isWrong ? fail : resolve)(promise, value);
}

function queueMicrotask(act) {
  if (typeof act !== "function") wrong("queueMicrotask takes a function");
  $job(act);
}

// What a body is asked, where it stands, and how a promise is, as the machine has them.
const NEXT = 0;
const THROW = 1;
const RETURN = 2;
const OVER = 0;
const START = 1;
const YIELDS = 3;
const DELEGATES = 4;
const WAITS = 0;
const KEPT = 1;
const FAILED = 2;

const owed = {};
// The promises that failed while nobody waited for them.
const lost = [];

const isObject = (value) => (typeof value === "object" ? value !== null : typeof value === "function");
const wrong = (what) => {
  throw new TypeError(what);
};
const object = (value) => (isObject(value) ? value : wrong("an iterator gave what is not an object"));

let settle, follow, isOurs, look, request;

// Who waits for a promise is a list: what to do with the value, what to do with an error, and what comes of that: a promise,
// or for a class of the script what `made` gives. Without the last one, the first two are ours and never fail, but for the
// top of a file.
const react = (waiting, state, value) => {
  const act = waiting[state - 1];
  const next = waiting[2];
  if (!next) return act(value);
  if (typeof act === "function") {
    try {
      value = act(value);
      state = KEPT;
    } catch (error) {
      value = error;
      state = FAILED;
    }
  }
  if (isOurs(next)) (state === KEPT ? resolve : fail)(next, value);
  else (0, state === KEPT ? next.resolve : next.reject)(value);
};

const fail = (promise, error) => settle(promise, FAILED, error);

const resolve = (promise, value) => {
  let then;
  if (value === promise) return fail(promise, new TypeError("a promise cannot wait for itself"));
  if (isObject(value)) {
    try {
      then = value.then;
    } catch (error) {
      return fail(promise, error);
    }
  }
  if (typeof then === "function") $job(join, promise, value, then);
  else settle(promise, KEPT, value);
};

// Something with a `then` of its own settles a promise.
const join = (promise, value, then) => {
  const [yes, no] = ways(promise);
  try {
    then.call(value, yes, no);
  } catch (error) {
    no(error);
  }
};

// The two functions that settle a promise, of which only the first call counts.
const ways = (promise) => {
  let isDone = false;
  const once = (act) => (value) => {
    if (!isDone) {
      isDone = true;
      act(promise, value);
    }
  };
  return [once(resolve), once(fail)];
};

// A promise of any class, and the two functions that settle it.
const made = (kind) => {
  let resolve, reject;
  const promise = new kind((yes, no) => {
    if (resolve !== undefined || reject !== undefined) wrong("a promise has only one pair of functions");
    resolve = yes;
    reject = no;
  });
  if (typeof resolve !== "function" || typeof reject !== "function") wrong("a promise needs two functions");
  return { promise, resolve, reject };
};

const promiseOf = (value, kind) => {
  if (isOurs(value) && value.constructor === kind) return value;
  const { promise, resolve } = made(kind);
  resolve(value);
  return promise;
};

const wait = (value, yes, no) => {
  try {
    value = promiseOf(value, Promise);
  } catch (error) {
    return no(error);
  }
  follow(value, [yes, no]);
};

const drive = (body, value, mode, promise) => {
  try {
    value = $resume(body, value, mode);
  } catch (error) {
    return fail(promise, error);
  }
  if ($state(body) === OVER) resolve(promise, value);
  else {
    const yes = (value) => drive(body, value, NEXT, promise);
    wait(value, yes, (error) => drive(body, error, THROW, promise));
  }
};

// `Promise.all` and those like it. `act` says what to do with one promise, and `last` with all that came of them.
const each = (kind, items, act, last) => {
  const { promise, resolve: yes, reject: no } = made(kind);
  const all = [];
  let left = 1;
  const end = () => {
    if (--left === 0) last(all, yes, no);
  };
  try {
    const { resolve } = kind;
    if (typeof resolve !== "function") wrong("it has no resolve");
    for (const item of items) {
      const at = all.push(undefined) - 1;
      let isDone = false;
      const put = (make) => (value) => {
        if (isDone) return;
        isDone = true;
        all[at] = make(value);
        return end();
      };
      left++;
      const [then, or] = act(put, yes, no);
      resolve.call(kind, item).then(then, or);
    }
    end();
  } catch (error) {
    no(error);
  }
  return promise;
};
const same = (value) => value;

class Promise {
  #state = WAITS;
  #value;
  #waiting = [];
  #isTaken = false;

  static {
    settle = (promise, state, value) => {
      const waiting = promise.#waiting;
      promise.#state = state;
      promise.#value = value;
      promise.#waiting = undefined;
      if (state === FAILED && !promise.#isTaken) {
        lost.push(promise);
        $last(look);
      }
      for (let i = 0; i < waiting.length; i++) $job(react, waiting[i], state, value);
    };
    follow = (promise, waiting) => {
      if (promise.#state === WAITS) promise.#waiting.push(waiting);
      else $job(react, waiting, promise.#state, promise.#value);
      promise.#isTaken = true;
    };
    isOurs = (value) => isObject(value) && #state in value;
    // Nothing runs any more, so nobody is going to take them.
    look = () => {
      while (lost.length > 0) {
        const promise = lost.splice(0, 1)[0];
        if (!promise.#isTaken) throw promise.#value;
      }
    };
  }

  constructor(act) {
    if (act === $end) return;
    if (typeof act !== "function") wrong("Promise takes a function");
    const [yes, no] = ways(this);
    try {
      act(yes, no);
    } catch (error) {
      no(error);
    }
  }

  then(yes, no) {
    if (!isOurs(this)) wrong("it is no promise");
    const kind = this.constructor;
    const isPlain = kind === undefined || kind === Promise;
    const next = isPlain ? new Promise($end) : made(kind);
    follow(this, [yes, no, next]);
    return isPlain ? next : next.promise;
  }

  catch(no) {
    return this.then(undefined, no);
  }

  finally(act) {
    if (typeof act !== "function") return this.then(act, act);
    const kind = this.constructor ?? Promise;
    return this.then(
      (value) => promiseOf(act(), kind).then(() => value),
      (error) =>
        promiseOf(act(), kind).then(() => {
          throw error;
        }),
    );
  }

  static resolve(value) {
    return promiseOf(value, isObject(this) ? this : wrong("Promise.resolve has no this"));
  }

  static reject(error) {
    const { promise, reject } = made(this);
    reject(error);
    return promise;
  }

  static withResolvers() {
    return made(this);
  }

  static all(items) {
    return each(this, items, (put, yes, no) => [put(same), no], (all, yes) => yes(all));
  }

  static allSettled(items) {
    const act = (put) => [
      put((value) => ({ status: "fulfilled", value })),
      put((reason) => ({ status: "rejected", reason })),
    ];
    return each(this, items, act, (all, yes) => yes(all));
  }

  static any(items) {
    const last = (all, yes, no) => no(new AggregateError(all, "All promises were rejected"));
    return each(this, items, (put, yes) => [yes, put(same)], last);
  }

  static race(items) {
    return each(this, items, (put, yes, no) => [yes, no], () => {});
  }
}
$define(Promise.prototype, Symbol.toStringTag, "Promise", undefined, 4);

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
    const promise = new Promise($end);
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
    if (method == null) return promiseOf({ value: values[0], done: true }, Promise);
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
