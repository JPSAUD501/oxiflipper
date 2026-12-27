// SPDX-License-Identifier: GPL-3.0-only
// A small store, as people build it for a screen.
const createStore = (reduce, state) => {
  const listeners = new Set();
  return {
    get state() {
      return state;
    },
    dispatch(action) {
      state = reduce(state, action);
      listeners.forEach(listener => listener(state));
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
};

const store = createStore((state, { type, by = 1 }) => {
  switch (type) {
    case "up":
      return { ...state, count: state.count + by, last: "up" };
    case "down":
      return { ...state, count: Math.max(0, state.count - by), last: "down" };
    default:
      return state;
  }
}, { count: 0 });

const stop = store.subscribe(({ count, last }) => console.log(last, count));
store.dispatch({ type: "up" });
store.dispatch({ type: "up", by: 5 });
stop();
store.dispatch({ type: "down", by: 10 });
console.log(JSON.stringify(store.state));
