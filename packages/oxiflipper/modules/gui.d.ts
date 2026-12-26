/**
 * The display. Each screen is a view, made by a module of its own such as `oxiflipper/gui/submenu`, and
 * `viewDispatcher` says which one shows. The loop of `oxiflipper/event_loop` has to run for the keys to work.
 */

import type { Contract } from "./event_loop.js";

export * as default from "./gui.js";

declare const view: unique symbol;

/** A screen that a script made. */
export interface View {
  readonly [view]: true;
}

/** A screen with properties, which can change while it shows. */
export interface ViewWith<Properties> extends View {
  set<Name extends keyof Properties>(name: Name, value: NonNullable<Properties[Name]>): void;
}

/** A screen made of parts, such as the rows of a list. */
export interface ViewOf<Properties, Child> extends ViewWith<Properties> {
  addChild(child: Child): void;
  resetChildren(): void;
  /** Takes all parts away and puts these there. */
  setChildren(children: readonly Child[]): void;
}

/** The letters of the display. `bit_numbers` is another name of `big_numbers`. */
export type Font = "primary" | "secondary" | "keyboard" | "big_numbers" | "bit_numbers";

/** What a key did: `short` or `long` comes when it is let go or was held, and `repeat` while it is held. */
export type InputType = "press" | "release" | "short" | "long" | "repeat";

export interface ViewDispatcher {
  /** Numbers that the script sent to itself with `sendCustom`. */
  readonly custom: Contract<number>;
  /** The person asked for the screen before. */
  readonly navigation: Contract;
  readonly currentView: View | null;
  /** Shows this view. */
  switchTo(view: View): void;
  /** Gives false when too many are waiting, and this one is lost then. */
  sendCustom(event: number): boolean;
  /** `back` leaves the display to the output of the script, and `front` brings the view again. */
  sendTo(place: "front" | "back"): void;
}

export declare const viewDispatcher: ViewDispatcher;
