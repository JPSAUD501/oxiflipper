/**
 * Waits for things to happen, such as a press or the end of a timer, and calls a function for each.
 *
 * A script that listens to something has to `run` the loop: a subscription alone does not keep it alive.
 */

export * as default from "./event_loop.js";

declare const item: unique symbol;

/** Something that happens, and gives an `Item` each time. Only `subscribe` can do something with it. */
export interface Contract<Item = undefined> {
  readonly [item]: Item;
}

export interface Subscription {
  /** Ends it. The function is not called again. */
  cancel(): void;
}

/** Hands values from one place of the script to another, in their order. */
export interface Queue<Item> {
  /** One event for each value that was sent. */
  readonly input: Contract<Item>;
  /** Gives false when the queue is full, and the value is not in it then. */
  send(value: Item): boolean;
}

/**
 * Calls `callback` each time that the event happens, with the subscription, what the event gives and `state`.
 *
 * A list that the callback gives back takes the place of `state` in the next call, and has to have the same length.
 */
export declare function subscribe<Item, State extends unknown[] | []>(
  contract: Contract<Item>,
  callback: (subscription: Subscription, item: Item, ...state: State) => State | undefined | void | Promise<void>,
  ...state: State
): Subscription;

/** Goes on when `stop` was called. */
export declare function run(): Promise<void>;
export declare function stop(): void;

/** An event after `milliseconds`: once, or again and again. The time starts when somebody subscribes. */
export declare function timer(mode: "oneshot" | "periodic", milliseconds: number): Contract;

/** A queue with room for `length` values. */
export declare function queue<Item = unknown>(length: number): Queue<Item>;
