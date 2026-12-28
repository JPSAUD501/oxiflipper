// SPDX-License-Identifier: GPL-3.0-only
// Remembers what was worked out, and forgets the oldest.
class Cache extends Map {
  constructor(most) {
    super();
    this.most = most;
  }
  set(key, value) {
    this.delete(key);
    if (this.size === this.most) this.delete(this.keys().next().value);
    return super.set(key, value);
  }
  get(key) {
    if (!this.has(key)) return undefined;
    const value = super.get(key);
    this.set(key, value);
    return value;
  }
}
const memo = (work, cache = new Cache(3)) => key => cache.get(key) ?? cache.set(key, work(key)).get(key);

let calls = 0;
const square = memo(n => (calls++, n * n));
console.log([1, 2, 3, 1, 4, 1, 2].map(square).join(), calls);
const fib = memo(n => (n < 2 ? n : fib(n - 1) + fib(n - 2)), new Map());
console.log(fib(60));
