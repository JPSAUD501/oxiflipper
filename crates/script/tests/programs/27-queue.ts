// SPDX-License-Identifier: GPL-3.0-only
// A queue that somebody fills while somebody else waits for it.
class Queue<T> implements AsyncIterable<T> {
  #items: T[] = [];
  #waiting: ((item: IteratorResult<T>) => void)[] = [];
  #isClosed = false;

  push(...items: T[]): void {
    for (const item of items) {
      const next = this.#waiting.shift();
      next ? next({ value: item, done: false }) : this.#items.push(item);
    }
  }
  close(): void {
    this.#isClosed = true;
    this.#waiting.splice(0).forEach(next => next({ value: undefined, done: true }));
  }
  [Symbol.asyncIterator](): AsyncIterator<T> {
    return {
      next: () => {
        if (this.#items.length > 0) return Promise.resolve({ value: this.#items.shift()!, done: false });
        if (this.#isClosed) return Promise.resolve({ value: undefined as never, done: true });
        return new Promise(resolve => this.#waiting.push(resolve));
      },
    };
  }
}

const queue = new Queue<string>();
queue.push("early");
setTimeout(() => queue.push("a", "b"), 2);
setTimeout(() => { queue.push("last"); queue.close(); }, 6);
for await (const item of queue) console.log(item);
console.log("closed");
