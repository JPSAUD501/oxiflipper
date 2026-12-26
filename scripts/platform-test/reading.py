# SPDX-License-Identifier: GPL-3.0-only
"""Reads a picture of the display as a person does: its words, what is selected, and what OK says that it does.

The letters come from the source of the design system, so this changes with them. A letter counts when each of its dots
is right. Accents are read and dropped: `Começar` is `Comecar`."""

import re
from collections.abc import Iterator
from functools import cache
from pathlib import Path
from typing import NamedTuple

LETTERS = Path(__file__).resolve().parents[2] / "crates/design/src/letters.rs"
WIDTH, HEIGHT = 128, 64
LINE = 10
"""From the top of an accent to the end of a tail."""
SPACE = range(4, 8)
"""So many clear columns are a space. Fewer are inside of a word, because some letters begin or end with a clear one."""

ENOUGH = 5
"""So many letters are not there by chance on a picture that is held in another way."""

PRESS = (".###.", "#####", "#####", "#####", ".###.")
EARLY_PRESS = (".###.", "#...#", "#...#", "#...#", ".###.")
HELD = (".###.......", "#####.#####", "#####.#...#", "#####.#####", ".###.......")
EARLY_HELD = (".###.......", "#...#.#####", "#...#.#...#", "#...#.#####", ".###.......")
"""What crates/design/src/action.rs draws before the words of OK."""
BUTTON = 15
"""How tall the box is that a remote has around the words of OK."""
RIGHT = ("#...", "##..", "###.", "####", "###.", "##..", "#...")
LEFT = tuple(row[::-1] for row in RIGHT)

GRIPS = {
    "landscape": lambda x, y: y * WIDTH + x,
    "left hand": lambda x, y: (HEIGHT - 1 - y) * WIDTH + WIDTH - 1 - x,
    "portrait": lambda x, y: (HEIGHT - 1 - x) * WIDTH + y,
    "portrait, turned": lambda x, y: x * WIDTH + WIDTH - 1 - y,
}
"""Where on the display a dot of the picture is, for each way to hold it."""

ACCENTS = {
    "acute": ("áéíóúÁÉÍÓÚ", "aeiouAEIOU", (".#", "#."), (".##", "##.")),
    "grave": ("àèìòùÀÈÌÒÙ", "aeiouAEIOU", ("#.", ".#"), ("##.", ".##")),
    "circumflex": ("âêîôûÂÊÎÔÛ", "aeiouAEIOU", (".#.", "#.#"), (".#.", "#.#")),
    "tilde": ("ãõñÃÕÑ", "aonAON", (".#.#", "#.#."), (".#.#", "#.#.")),
    "diaeresis": ("äëïöüÄËÏÖÜ", "aeiouAEIOU", ("#.#", "..."), ("#.#", "...")),
    "cedilla": ("çÇ", "cC", (".#", "#."), (".##", "##.")),
}

LEFT_OUT = {
    "sends": r"send|use|start|begin|run|test|click|press|turn on|control|go on|try again|allow|pair|log in|yes|install"
    r"|enviar|usar|comecar|rodar|testar|clicar|apertar|ligar|controlar|continuar|repetir|permitir|parear|entrar|sim"
    r"|instalar",
    "writes": r"save|write|record|copy|rename|move|restore|put back|repair|update|replace|make|create"
    r"|salvar|escrever|gravar|copiar|renomear|mover|levar|devolver|por no cartao|repor|reparar|atualizar|substituir"
    r"|trocar|criar|travar|destravar",
    "erases": r"delete|erase|empty it|format|reset|forget|remove|clear|zero"
    r"|apagar|excluir|esvaziar|formatar|restaurar|esquecer|remover|tirar|limpar|zerar",
    "ends it": r"turn off|restart|desligar|reiniciar",
}
"""What nobody here confirms, by the words that every area has for it. An accent is not there."""
OPENS = ("open", "abrir")
"""With this on OK any row can be opened, also one with such a word: to open a thing never sends and never writes."""


class Piece(NamedTuple):
    """Words in one row, from the corner of their first letter."""

    x: int
    y: int
    width: int
    text: str
    is_bold: bool
    is_selected: bool

    @property
    def end(self) -> int:
        return self.x + self.width


def rows_of(drawing: str) -> tuple[str, ...]:
    return tuple(drawing.split("/"))


@cache
def alphabet() -> dict[tuple[int, ...], tuple[str, bool]]:
    """The columns of each letter from top to bottom, and which letter that is, and whether it is a bold one."""
    source, found = LETTERS.read_text(), dict[tuple[int, ...], tuple[str, bool]]()
    drawn = r"\('(\\?.)', (-?\d+), \"([#./]+)\"\)"
    tables = {name: source[source.index(f"static {name}: [Letter") :].split("]);")[0] for name in ("REGULAR", "BOLD")}
    for name, table in tables.items():
        letters = {hit[0][-1]: (int(hit[1]), rows_of(hit[2])) for hit in re.findall(drawn, table)}
        if len(letters) != 94:
            raise ValueError(f"{LETTERS} has {len(letters)} letters in {name} that reading.py understands, and not 94")
        # Where two look the same, a word has the letter rather than the sign.
        for letter in sorted(letters, key=lambda letter: not letter.isalnum()):
            top, rows = letters[letter]
            found.setdefault(columns(dots_of(rows, top + 1)), (letter, name == "BOLD"))
        for accented, bases, regular, bold in ACCENTS.values():
            mark = bold if name == "BOLD" else regular
            for letter, base in zip(accented, bases, strict=True):
                found.setdefault(columns(accented_dots(letter, base, letters[base], mark)), (base, name == "BOLD"))
    return found


def dots_of(rows: tuple[str, ...], top: int, left: int = 0) -> set[tuple[int, int]]:
    return {(left + x, top + y) for y, row in enumerate(rows) for x, dot in enumerate(row) if dot == "#"}


def accented_dots(
    letter: str, base: str, drawn: tuple[int, tuple[str, ...]], mark: tuple[str, ...]
) -> set[tuple[int, int]]:
    """As `Canvas::letter` puts a mark on its letter."""
    top, rows = drawn
    width = max(len(rows[0]), len(mark[0]))
    dots = dots_of(rows, top + 1, (width - len(rows[0])) // 2)
    is_below = letter in "çÇ"
    if not is_below and base == "i":
        dots = {(x, y) for x, y in dots if y >= 3}
    if not is_below and base.isupper():
        dots = {(x, y + 1 if y < 3 else y) for x, y in dots if y != 3}
    left = (width - len(mark[0]) + (letter in "áéíóúÁÉÍÓÚ")) // 2
    return dots | dots_of(mark, 8 if is_below else 0, left)


def columns(dots: set[tuple[int, int]]) -> tuple[int, ...]:
    """Without the clear ones on both sides."""
    first, last = min(x for x, _ in dots), max(x for x, _ in dots)
    return tuple(sum(1 << y for x, y in dots if x == column) for column in range(first, last + 1))


class Page:
    """What a person reads on it, held like this."""

    def __init__(self, dots: bytes, grip: str):
        self.dots, self.grip = dots, grip
        self.width, self.height = (HEIGHT, WIDTH) if grip.startswith("portrait") else (WIDTH, HEIGHT)
        place = GRIPS[grip]
        # One number for each column, with a clear row over the first.
        self.columns = [sum(dots[place(x, y)] << y + 1 for y in range(self.height)) for x in range(self.width)]
        self.pieces = sorted(self._best(), key=lambda piece: (piece.y, piece.x))
        self.letters = sum(len(piece.text) for piece in self.pieces)
        title = list[Piece]()
        for piece in (piece for piece in self.pieces if piece.is_bold and not piece.is_selected):
            if piece.y <= (title[-1].y + LINE + 1 if title else 2):
                title.append(piece)
        self.title = " ".join(piece.text for piece in title)
        button = self._button()
        self.is_remote = button is not None
        if button:
            left, top, right = button
            words = (piece for piece in self.pieces if left < piece.x < right and top < piece.y < top + BUTTON)
            acts = [next(words, None), None, None, None]
        else:
            acts = [self._beside(*marks) for marks in ((PRESS, EARLY_PRESS), (HELD, EARLY_HELD), (LEFT,), (RIGHT,))]
        self.ok, self.held, self.left, self.right = (piece.text if piece else "" for piece in acts)
        self.selected = " ".join(piece.text for piece in self.pieces if piece.is_selected and piece not in acts)

    def _best(self) -> list[Piece]:
        """Where two readings lie over each other, the one with more letters."""
        rows = range(-1, self.height - LINE + 2)
        found = [piece for is_selected in (False, True) for y in rows for piece in self._line(y, is_selected)]
        kept = list[Piece]()
        for piece in sorted(found, key=lambda piece: -len(piece.text)):
            near = (other for other in kept if abs(piece.y - other.y) < LINE - 1)
            if not any(piece.x < other.end and other.x < piece.end for other in near):
                kept.append(piece)
        return kept

    def _line(self, y: int, is_selected: bool) -> Iterator[Piece]:
        full = (1 << LINE) - 1
        rows = [column >> y + 1 & full ^ (full if is_selected else 0) for column in self.columns]
        known = alphabet()
        text, weights, start, end = "", list[bool](), 0, 0

        def piece() -> Iterator[Piece]:
            words = [letter for letter in text if letter.isalnum()]
            # Drawings are full of strokes that look like some of these.
            if len(words) >= 2 and len(set(words) - set("lI1")) >= 1:
                yield Piece(start, y, end - start, text, sum(weights) * 2 > len(weights), is_selected)

        x = 0
        while x < self.width:
            if not rows[x]:
                x += 1
                continue
            stop = next((at for at in range(x, self.width) if not rows[at]), self.width)
            letter = known.get(tuple(rows[x:stop]))
            gap = x - end
            if text and (letter is None or gap not in SPACE and gap >= SPACE.start):
                yield from piece()
                text, weights = "", []
            if letter:
                text, start = (text + " " if gap in SPACE else text, start) if text else ("", x)
                text += letter[0]
                weights.append(letter[1])
            x = end = stop
        yield from piece()

    def _find(self, drawing: tuple[str, ...]) -> Iterator[tuple[int, int]]:
        """Each place where it is, dark or, in the selected row, clear, with nothing beside it."""
        tall, wide = len(drawing), len(drawing[0])
        full = (1 << tall) - 1
        wanted = [0, *(sum((row[x] == "#") << y for y, row in enumerate(drawing)) for x in range(wide)), 0]
        turned = [column ^ full for column in wanted]
        for y in range(self.height - tall + 1):
            rows = [0, *(column >> y + 1 & full for column in self.columns), 0]
            for x in range(self.width - wide + 1):
                if rows[x + 1] in (wanted[1], turned[1]) and rows[x : x + len(wanted)] in (wanted, turned):
                    yield x, y

    def said(self) -> list[str]:
        """All of its words, wherever they are."""
        return sorted(word for piece in self.pieces for word in piece.text.split())

    def words(self) -> tuple[tuple[int, int, str, bool], ...]:
        """What is where, and what of it is selected. The time goes on by itself, so it is not one of them."""
        time = re.compile(r"\d?\d:\d\d(:\d\d)?")
        return tuple((piece.x, piece.y, time.sub(":", piece.text), piece.is_selected) for piece in self.pieces)

    def _beside(self, *drawings: tuple[str, ...]) -> Piece | None:
        """The words after one of them."""
        for drawing in drawings:
            for x, y in self._find(drawing):
                end = x + len(drawing[0])
                for piece in self.pieces:
                    if 0 < piece.x - end <= 4 and abs(piece.y - y) <= 4:
                        return piece
        return None

    def _button(self) -> tuple[int, int, int] | None:
        """The box in the middle of a remote, as crates/design/src/pad.rs draws it: its left, top and right."""
        middle = self.width // 2
        for top in range(self.height - BUTTON + 1):
            band = (1 << BUTTON) - 1
            edges, side = 1 | 1 << BUTTON - 1, band >> 2 << 1
            box = [column >> top + 1 & band for column in self.columns]
            if any(column & edges != edges for column in box[middle - 4 : middle + 4]):
                continue
            left = next((x for x in range(middle, -1, -1) if box[x] & edges != edges), 0)
            right = next((x for x in range(middle, self.width) if box[x] & edges != edges), 0)
            if box[left] == side == box[right]:
                return left, top, right
        return None

    def left_out(self, key: str, is_held: bool) -> tuple[str, str] | None:
        """Why nobody presses this key here, and the words that say so."""
        if key == "back" or key in ("up", "down") and not self.is_remote:
            return None
        if self.is_remote and (key != "ok" or self.ok.upper() in ("", "OK")):
            return "sends", "a key of a remote"
        own = {"ok": self.held if is_held else "", "left": self.left, "right": self.right}[key]
        # In a row with a choice, Left and Right do what OK does.
        said = own or self.ok
        if said.lower() in OPENS:
            return None
        for words in (said, self.selected):
            for why, wanted in LEFT_OUT.items():
                if re.search(rf"\b({wanted})\b", words.lower()):
                    return why, words
        return None


def read(dots: bytes, before: str = "landscape") -> Page:
    """Held in the way that says most. When none says anything, the way is what it was before."""
    first = Page(dots, before)
    if first.letters >= ENOUGH:
        return first
    return max((first, *(Page(dots, grip) for grip in GRIPS if grip != before)), key=lambda page: page.letters)
