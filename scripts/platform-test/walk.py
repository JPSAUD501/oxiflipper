# SPDX-License-Identifier: GPL-3.0-only
"""Goes through every screen that keys can reach, held in one way and in one language.

It keeps the moment at which it saw each screen first, and tries each key from there. So the keys to a screen are the
fewest from a cold start, and what one try changed is not there for the next. A new screen is left with Back before
anything else is tried on it. After that, whatever has had the fewest steps has the next one: a game or a long list does
not take them all."""

import re
from collections import Counter, deque
from collections.abc import Iterable
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

from machine import LATE, OTHER_SCREEN, WIRE, Ended, Failure, Machine
from reading import GRIPS, Page, read

MS = 1000
TAP, HOLD = 100 * MS, 700 * MS
"""For how long a finger is down."""
HELD = 500 * MS
"""When a key that stays down does what it does held: `HOLD` in crates/design/src/keys.rs."""
STILL, LONGEST = 400 * MS, 2500 * MS
"""It looks at a picture that did not change for so long, and at one that never rests after the second."""
START = 3000 * MS
"""The device shows how it starts first, and is there after that."""
ALIKE, ALIKE_WITHOUT_WORDS = 800, 100
"""So many of the 8192 dots may differ when a picture has the same words in the same places, or when it has none. The
dolphin moves, a row has a tick or not, and it is the same screen."""

SETTINGS, LANGUAGE, TURN = r"settings|ajustes", r"language|idioma", r"turn|girar tela"
LANGUAGES = {"en": "english", "pt-BR": "portugues"}


class Limits(NamedTuple):
    stack: int
    """In bytes. This much of the stack was never used."""
    wait: int
    """In microseconds. Nobody has to wait longer for a turn."""


class Press(NamedTuple):
    key: str
    is_held: bool = False

    def __str__(self) -> str:
        name = "OK" if self.key == "ok" else self.key.capitalize()
        return f"hold {name}" if self.is_held else name


TRIES = tuple(Press(key) for key in ("ok", "down", "up", "right", "left"))
FIRST_TRIES = (Press("ok", True), Press("back", True))
"""What is tried only on the first screen of a place, because it does the same on the others."""


def said(keys: Iterable[Press]) -> str:
    """Such as `Down x3, OK`."""
    runs = list[tuple[Press, int]]()
    for key in keys:
        runs[-1:] = [(key, runs[-1][1] + 1)] if runs and runs[-1][0] == key else [*runs[-1:], (key, 1)]
    return ", ".join(f"{key} x{count}" if count > 1 else str(key) for key, count in runs) or "nothing"


class Look(NamedTuple):
    """What there was after a key."""

    page: Page
    moves: bool
    wait: int
    answer: int | None
    """From the last thing that the finger did to the first picture that is another one, in microseconds."""
    stack: int


@dataclass
class Screen:
    number: int
    page: Page
    keys: tuple[Press, ...]
    stack: int
    moves: bool
    wait: int
    answer: int | None = None
    back: tuple[Press, int] | None = None
    """What leaves it, and where to."""
    is_stuck: bool = False
    to_try: deque[Press] = field(default_factory=deque)

    @property
    def place(self) -> str:
        # The time is a word of its own at the top, and goes on.
        words = (piece.text for piece in self.page.pieces if ":" not in piece.text)
        return self.page.title or next(words, "without words")

    @property
    def name(self) -> str:
        return f"{self.place}: {self.page.selected}" if self.page.selected else self.place


@dataclass
class Fault:
    kind: str
    place: str
    keys: tuple[Press, ...]
    says: str
    size: int = 0
    comes_again: bool | None = None


class LeftOut(NamedTuple):
    place: str
    why: str
    words: str
    key: str


class Hands:
    """Presses keys, and looks at what comes of it."""

    def __init__(self, machine: Machine):
        self.machine = machine
        self.page = Page(machine.picture(), "landscape")
        self.moves = False

    def start(self) -> Look:
        machine = self.machine
        while not any(machine.picture()):
            machine.turn()
        self._watch(machine.clock() + START)
        self._watch(machine.clock() + LONGEST, STILL)
        return self._look(None)

    def press(self, press: Press) -> Look:
        machine, before, moved = self.machine, self.page, self.moves
        machine.longest = 0
        changed = list[tuple[int, bytes]]()
        for is_down in (True, False):
            did = machine.clock()
            machine.finger(press.key, is_down)
            pictures = (
                self._watch(did + (HOLD if press.is_held else TAP)) if is_down else self._watch(did + LONGEST, STILL)
            )
            changed += ((at - did, dots) for at, dots in pictures)
        # Where something moves anyway, only another screen is an answer.
        others = (at for at, dots in changed if not moved or not is_same(before, read(dots, before.grip)))
        answer = next(others, None)
        # A held key is one from there on, and that is what the person waits from.
        return self._look(answer - HELD if answer and press.is_held and answer >= HELD else answer)

    def _look(self, answer: int | None) -> Look:
        machine = self.machine
        self.page = read(machine.picture(), self.page.grip)
        return Look(self.page, self.moves, machine.longest, answer, machine.stack_left())

    def _watch(self, until: int, still: int | None = None) -> list[tuple[int, bytes]]:
        """Up to this time, or until the picture is still for so long. Says when there was another one, and which."""
        machine, changed = self.machine, list[tuple[int, bytes]]()
        now = rests = machine.clock()
        last, drawn = machine.picture(), now
        while now < until and (still is None or now - rests < still):
            turn = machine.turn()
            now = machine.clock()
            drawn = turn.ended if turn.draws else drawn
            # It goes to the display while the tasks already do something else.
            if now - drawn < LATE and (dots := machine.picture()) != last:
                last, rests = dots, now
                changed.append((drawn + WIRE, dots))
        self.moves = still is not None and now - rests < still
        return changed


def is_same(one: Page, other: Page) -> bool:
    if one.grip != other.grip or one.words() != other.words():
        return False
    differing = sum(a != b for a, b in zip(one.dots, other.dots, strict=True))
    return differing <= (ALIKE if one.pieces else ALIKE_WITHOUT_WORDS)


class Walk:
    def __init__(self, firmware: Path, card: Path | None, language: str, grip: str, steps: int, limits: Limits):
        self.firmware, self.card, self.limits = firmware, card, limits
        self.language, self.grip, self.most = language, grip, steps
        self.steps = 0
        self.keys = tuple[Press, ...]()
        self.screens, self.faults = list[Screen](), list[Fault]()
        self.left_out = dict[LeftOut, None]()
        self.others = set[str]()
        self.spent = Counter[str]()
        self.start: Look | None = None

    @property
    def name(self) -> str:
        return f"{self.language}, {self.grip}"

    def run(self) -> None:
        self.machine = Machine(self.firmware, self.card)
        try:
            self.hands = Hands(self.machine)
            self._begin()
            self._explore()
        except Ended as ended:
            self.faults.append(Fault("ends", "On the way to the first screen", self.keys, str(ended)))
        finally:
            self.machine.close()
            del self.machine
        del self.hands
        self._judge_ways()
        for fault in self.faults:
            self._again(fault)

    def _begin(self) -> None:
        """To the language and the way to hold it, and then to where Back ends. That is the first screen of the walk, and
        not always the one that the device starts with."""
        self.start = self.hands.start()
        self._judge("The start", self.start, ())
        if self.language != "en":
            self._shortcut(SETTINGS)
            self._go(Press("ok"))
            self._row(LANGUAGE)
            # Without the card, the plain page of the settings has it as one row, which OK changes.
            if LANGUAGES[self.language] not in self._go(Press("ok")).selected.lower():
                self._row(LANGUAGES[self.language])
                self._go(Press("ok"))
            self._home()
        if self.hands.page.grip != self.grip:
            self._shortcut(TURN)
            for _ in GRIPS:
                if self._go(Press("ok")).grip == self.grip:
                    break
            else:
                raise Failure(OTHER_SCREEN, f"OK on {TURN} never holds it in {self.grip}")
        page = self._home()
        self._add(Look(page, self.hands.moves, 0, None, self.machine.stack_left()), self.keys)

    def _go(self, press: Press) -> Page:
        self.keys = (*self.keys, press)
        return self.hands.press(press).page

    def _shortcut(self, wanted: str) -> None:
        self._go(Press("back", True))
        self._row(wanted)

    def _row(self, wanted: str) -> None:
        for _ in range(50):
            page = self.hands.page
            if re.match(rf"({wanted})\b", page.selected.lower()):
                return
            self._go(Press("down"))
        raise Failure(OTHER_SCREEN, f"Nothing says {wanted} after {said(self.keys)}")

    def _home(self) -> Page:
        """Back until that does nothing."""
        for _ in range(10):
            before = self.hands.page
            # The last one does nothing, so it is not one of the keys.
            look = self.hands.press(Press("back"))
            if is_same(before, look.page):
                return look.page
            self.keys = (*self.keys, Press("back"))
        raise Failure(OTHER_SCREEN, f"Back does not end after {said(self.keys)}")

    def _add(self, look: Look, keys: tuple[Press, ...]) -> Screen:
        screen = Screen(len(self.screens), look.page, keys, look.stack, look.moves, look.wait, look.answer)
        is_first = all(screen.place != other.place for other in self.screens)
        self.screens.append(screen)
        self.machine.save(f"screen{screen.number}")
        if look.page.grip != self.grip:
            self.others.add(look.page.grip)
            return screen
        for press in (*TRIES, *(FIRST_TRIES if is_first else ())):
            if out := look.page.left_out(press.key, press.is_held):
                self.left_out[LeftOut(screen.place, *out, str(press))] = None
            else:
                screen.to_try.append(press)
        return screen

    def _explore(self) -> None:
        self._leave(self.screens[0])
        while self.steps < self.most:
            waiting = [screen for screen in self.screens if screen.to_try]
            if not waiting:
                return
            screen = min(waiting, key=lambda screen: (self.spent[screen.place], len(screen.keys), screen.number))
            self._try(screen, screen.to_try.popleft())
            if not screen.to_try:
                self.machine.forget(f"screen{screen.number}")

    def _try(self, screen: Screen, press: Press) -> Screen | None:
        """Where it leads, or nothing when it ended there."""
        self.steps += 1
        self.spent[screen.place] += 1
        self._go_to(screen)
        keys, sent = (*screen.keys, press), self.machine.sent()
        try:
            look = self.hands.press(press)
        except Ended as ended:
            self.faults.append(Fault("ends", screen.place, keys, str(ended)))
            return None
        for kind, size in self.machine.sent().items():
            if size != sent.get(kind, 0):
                self._blame(Fault("sends", screen.place, keys, f"It wrote to {kind}, and nobody was asked for that"))
        known = next((other for other in self.screens if is_same(other.page, look.page)), None)
        self._judge(known.place if known else "", look, keys, screen.stack)
        if known:
            known.wait = max(known.wait, look.wait)
            known.stack = min(known.stack, look.stack)
            if look.answer is not None and known is not screen:
                known.answer = max(known.answer or 0, look.answer)
            return known
        found = self._add(look, keys)
        self._leave(found)
        return found

    def _leave(self, screen: Screen) -> None:
        for press in (Press("back"), Press("back", True)):
            if self.steps >= self.most or press.is_held and self.is_first(screen.page):
                return
            if press in screen.to_try:
                screen.to_try.remove(press)
            to = self._try(screen, press)
            if to is None:
                return
            # A held Back opens the shortcuts over any screen, and what only leads back here is no way out.
            if to is not screen and not (press.is_held and self._comes_back(screen)):
                screen.back = (press, to.number)
                return
        screen.is_stuck = True

    def _comes_back(self, screen: Screen) -> bool:
        """Whether Back leads to it from where a held Back leads."""
        self.steps += 1
        self._go_to(screen)
        try:
            self.hands.press(Press("back", True))
            return is_same(self.hands.press(Press("back")).page, screen.page)
        except Ended as ended:
            keys = (*screen.keys, Press("back", True), Press("back"))
            self.faults.append(Fault("ends", screen.place, keys, str(ended)))
            return False

    def _go_to(self, screen: Screen) -> None:
        self.machine.load(f"screen{screen.number}")
        self.hands.page, self.hands.moves = screen.page, screen.moves

    def _judge(self, name: str, look: Look, keys: tuple[Press, ...], before: int | None = None) -> None:
        place = name or look.page.title or said(keys)
        if look.wait > self.limits.wait:
            says = f"Nobody else had a turn for {look.wait / MS:.1f} ms"
            self._blame(Fault("waits", place, keys, says, look.wait))
        # It only gets less on the way, so what was too little before is not the fault of this key.
        if look.stack < self.limits.stack and (before is None or before >= self.limits.stack):
            self._blame(Fault("stack", place, keys, f"{look.stack} bytes of the stack are left", -look.stack))

    def _blame(self, fault: Fault) -> None:
        """One of a kind for each place, the worst."""
        same = next((other for other in self.faults if (other.kind, other.place) == (fault.kind, fault.place)), None)
        if same is None:
            self.faults.append(fault)
        elif fault.size > same.size:
            self.faults[self.faults.index(same)] = fault

    def is_first(self, page: Page) -> bool:
        """Whether it is the first screen, also when it is held in another way and its words have other places."""
        return is_same(page, self.first) or page.grip != self.first.grip and page.said() == self.first.said()

    def _judge_ways(self) -> None:
        for screen in self.screens[1:]:
            seen, at = {screen.number}, screen
            while not self.is_first(at.page) and at.back and at.back[1] not in seen:
                at = self.screens[at.back[1]]
                seen.add(at.number)
            if self.is_first(at.page) or at.back is None and not at.is_stuck:
                continue
            if at.back:
                says = f"Back goes round in {len(seen)} screens, and never to the first one"
            elif at is screen:
                says = "Back does nothing, and a held Back leads nowhere else"
            else:
                continue  # The one that Back leads to has the fault.
            self._blame(Fault("no way back", screen.place, screen.keys, says))

    def _again(self, fault: Fault) -> None:
        """From a cold start, with its keys alone."""
        machine = Machine(self.firmware, self.card)
        try:
            hands = Hands(machine)
            look = hands.start()
            for press in fault.keys[:-1]:
                hands.press(press)
            sent = machine.sent()
            for press in fault.keys[-1:]:
                look = hands.press(press)
            match fault.kind:
                case "waits":
                    fault.comes_again = look.wait > self.limits.wait
                case "stack":
                    fault.comes_again = look.stack < self.limits.stack
                case "sends":
                    fault.comes_again = machine.sent() != sent
                case "no way back":
                    fault.comes_again = not self._gets_home(hands)
                case _:
                    fault.comes_again = False
        except Ended:
            fault.comes_again = fault.kind == "ends"
        finally:
            machine.close()

    def _gets_home(self, hands: Hands) -> bool:
        for _ in range(20):
            before = hands.page
            if self.is_first(before):
                return True
            if is_same(before, hands.press(Press("back")).page):
                hands.press(Press("back", True))
        return False

    @property
    def first(self) -> Page:
        return self.screens[0].page

    @property
    def not_tried(self) -> int:
        return sum(len(screen.to_try) for screen in self.screens)
