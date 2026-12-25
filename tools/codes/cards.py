#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our card games are compared with to crates/golden/recorded/apps: blackjack, solitaire and videopoker.

    python3 tools/codes/cards.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and only gcc
is needed. The rules of each game are compiled as they are there, without the firmware and without what draws, and then
they are asked. The programs around them, with what their lines mean, are the three .c files beside this one.
"""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

RANKS = ["A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K"]
PACK = [f"{rank}{suit}" for suit in "SHCD" for rank in RANKS]
COMMENT = "# {what}\n# Made by tools/codes/cards.py, from Momentum-Apps 85b0cdb. {more}\n"


def rules(*files):
    """The sources one after the other, without what they include."""
    lines = "\n".join(file if isinstance(file, str) else file.read_text() for file in files).splitlines()
    return "\n".join(line for line in lines if not line.startswith(("#include", "#pragma"))) + "\n"


def between(file, start, end):
    text = file.read_text()
    first = text.index(start)
    return text[first : text.index(end, first)] if end else text[first:]


def build(place, name, sources):
    for file, text in sources.items():
        (Path(place) / file).write_text(text)
    program = Path(place) / name
    here = Path(__file__).with_name(f"{name}.c")
    subprocess.run(["gcc", "-std=gnu11", "-O1", "-w", f"-I{place}", here, "-o", program], check=True)
    return program


def ask(program, lines):
    text = "".join(f"{line}\n" for line in lines)
    return subprocess.run([program], input=text, capture_output=True, check=True, text=True).stdout.splitlines()


def record_blackjack(apps, folder):
    chance = random.Random(2026)
    app = apps / "blackjack"
    header = rules(app / "common/card.h", app / "common/queue.h", app / "common/menu.h", app / "defines.h")
    source = rules(
        between(app / "common/card.c", "void generate_deck", "void shuffle_deck"),
        between(app / "common/card.c", "uint8_t hand_count", "void draw_card_animation"),
        app / "common/queue.c",
        between(app / "common/menu.c", "void add_menu", "void render_menu"),
        app / "blackjack.c",
    )
    # What the program around it does itself: the keys, the clock and the screen.
    source = source[: source.index("static void input_callback")] + between(app / "blackjack.c", "void doubleAction", "int32_t blackjack_app")

    hands = [["AS"] * count for count in range(1, 22)]
    hands += [chance.choices(PACK, k=chance.choice([2, 2, 3, 3, 4, 5, 6])) for _ in range(300)]
    hands += [["AS"] * chance.randint(1, 3) + chance.choices(PACK, k=chance.randint(1, 4)) for _ in range(200)]
    games = []
    for _ in range(60):
        price = chance.choice([5, 10, 10, 25, 40])
        money = price * chance.randint(1, 8) + chance.choice([0, 0, 3])
        actions = "".join(chance.choices("hsd", [5, 6, 3], k=80))
        # More low cards than there are, in some of them, for long hands.
        weights = [chance.choice([1, 4]) if card[0] in "A23" else 1 for card in PACK]
        rounds = [" ".join(chance.choices(PACK, weights, k=30)) for _ in range(12)]
        games.append((money, price, actions, rounds))

    with tempfile.TemporaryDirectory() as place:
        program = build(place, "blackjack", {"blackjack_rules.h": header, "blackjack_rules.c": source})
        counts = ask(program, [f"count {' '.join(hand)}" for hand in hands])
        plays = ask(program, [f"play {money} {price} {actions} {' / '.join(rounds)}" for money, price, actions, rounds in games])

    more = "tools/codes/blackjack.c says what is in the lines."
    out = [COMMENT.format(what="What hands of Blackjack are worth, and games of it.", more=more), "\n[counts]\n"]
    out += [f"{count}: {' '.join(hand)}\n" for hand, count in zip(hands, counts, strict=True)]
    for at, ((money, price, actions, rounds), answer) in enumerate(zip(games, plays, strict=True)):
        out.append(f"\n[game {at}]\nmoney: {money}\nprice: {price}\nactions: {actions}\n")
        *ends, is_over = answer.split()
        for given, end in zip(rounds, ends):
            players, dealers, after = end.split(":")
            used = given.split()[: int(players) + int(dealers)]
            out.append(f"round: {' '.join(used)}\nends: {players} {dealers} {after}\n")
        out.append(f"over: {is_over}\n")
    (folder / "blackjack.golden").write_text("".join(out))


class Table:
    """What the answer to a game of Solitaire says."""

    def __init__(self, answer):
        fields = [field.split(": ", 1) for field in answer.split("|")]
        self.fields = fields
        one = dict(fields)
        cards = lambda text: [] if text == "-" else text.split()
        self.keys, self.end = one["keys"], one["end"]
        self.waste, self.hand = cards(one["waste"]), cards(one["hand"])
        self.stock = cards(one["stock"])
        self.homes = one["homes"].split()
        self.columns = [cards(value) for key, value in fields if key == "column"]
        self.hidden = [int(count) for count in one["hidden"].split()]
        self.x, self.y, self.depth = map(int, one["cursor"].split())


def worth(card):
    return RANKS.index(card[:-1]) + 1


def goes_on(card, column):
    if not column:
        return worth(card) == 13
    is_red = lambda card: card[-1] in "HD"
    return is_red(card) != is_red(column[-1]) and worth(card) + 1 == worth(column[-1])


def home_for(card, homes):
    for at, top in enumerate(homes):
        if top == "-" and worth(card) == 1 or top[-1] == card[-1] and worth(top) + 1 == worth(card):
            return at
    return None


def way(x, y, to_x, to_y, up="U"):
    """The keys from one place to another. With a free hand only a held Up leaves a column for sure."""
    keys = "" if y == to_y else "d" if to_y else up
    if not to_y:
        # Nothing is over the third column.
        x, to_x = min(x, 1) if x < 3 else x - 1, min(to_x, 1) if to_x < 3 else to_x - 1
    return keys + ("r" * (to_x - x) if to_x > x else "l" * (x - to_x))


def next_keys(table, chance):
    """What somebody who wants to win does next, with a free hand."""
    # A cursor in a column first goes back to its last card.
    start = "d" * max(0, table.depth - 1) if table.y else ""
    # Once the rest can be done by itself, a held OK would do that.
    is_held = table.end == "none" and chance.random() < 0.5
    if table.waste and home_for(table.waste[-1], table.homes) is not None:
        home = home_for(table.waste[-1], table.homes) + 3
        go = start + way(table.x, table.y, 1, 0)
        return go + ("K" if is_held else "k" + way(1, 0, home, 0) + "k")
    for x, column in enumerate(table.columns):
        if column and home_for(column[-1], table.homes) is not None:
            home = home_for(column[-1], table.homes) + 3
            go = start + way(table.x, table.y, x, 1)
            return go + ("K" if is_held else "k" + way(x, 1, home, 0, "u") + "k")
    for x, column in enumerate(table.columns):
        shown = column[table.hidden[x] :]
        if shown and (table.hidden[x] or worth(shown[0]) != 13):
            for to, other in enumerate(table.columns):
                if to != x and goes_on(shown[0], other):
                    go = start + way(table.x, table.y, x, 1) + "u" * (len(shown) - 1) + "k"
                    return go + way(x, 1, to, 1) + "k"
    if table.waste:
        for to, other in enumerate(table.columns):
            if goes_on(table.waste[-1], other):
                go = start + way(table.x, table.y, 1, 0)
                return go + "kd" + way(1, 1, to, 1) + "k"
    return start + way(table.x, table.y, 0, 0) + "k"


def record_solitaire(apps, folder):
    chance = random.Random(2026)
    app = apps / "solitaire"
    source = rules(
        app / "src/util/list.h",
        app / "src/util/list.c",
        app / "src/util/card.h",
        between(app / "src/util/card.c", "bool card_test_foundation", "List* deck_generate"),
        between(app / "src/util/card.c", "Card* deck_first_non_flipped(List* deck, int8_t* index) {", None),
        app / "game_state.h",
        app / "src/scene/play_screen.h",
        app / "src/scene/play_screen.c",
    )

    with tempfile.TemporaryDirectory() as place:
        program = build(place, "solitaire", {"solitaire_rules.c": source})
        tables = ask(program, [f"rules {card}" for card in PACK])
        games = []
        # Somebody who wants to win. Half of them go on by hand after the rest could be done by itself.
        while len(games) < 24:
            pack = chance.sample(PACK, 52)
            keys, is_patient, idle = "", len(games) % 2 == 1, 0
            table = Table(ask(program, [f"play . {' '.join(pack)}"])[0])
            while table.end != "solved" and len(keys) < 1800 and idle < 60:
                if table.end == "quick" and not is_patient:
                    break
                more = next_keys(table, chance)
                before = len(table.stock) + len(table.waste)
                keys += more
                answer = ask(program, [f"play {keys} {' '.join(pack)}"])[0]
                table = Table(answer)
                idle = idle + 1 if len(table.stock) + len(table.waste) == before and more.endswith("k") else 0
                assert not table.hand, (keys, answer)
            # Most deals are lost, and a few of those are enough.
            if table.end != "none" or chance.random() < 0.1:
                games.append((keys, pack))
        # Somebody who presses anything, short or held.
        for _ in range(40):
            pack = chance.sample(PACK, 52)
            games.append(("".join(chance.choices("lrudkLRUDK", [6, 6, 4, 4, 14, 1, 1, 1, 1, 2], k=500)), pack))
        answers = ask(program, [f"play {keys} {' '.join(pack)}" for keys, pack in games])

    more = "tools/codes/solitaire.c says what is in the lines."
    out = [COMMENT.format(what="Which cards go where in Solitaire, and games of it.", more=more)]
    for card, answer in zip(PACK, tables, strict=True):
        column, home = [field.split(":", 1)[1].strip() for field in answer.split("|")]
        out.append(f"\n[{card}]\ncolumn: {column or 'none'}\nhome: {home or 'none'}\n")
    for at, ((_, pack), answer) in enumerate(zip(games, answers, strict=True)):
        out.append(f"\n[game {at}]\npack: {' '.join(pack)}\n" + "".join(f"{field}\n" for field in answer.split("|")))
    (folder / "solitaire.golden").write_text("".join(out))


def record_videopoker(apps, folder):
    chance = random.Random(2026)
    source = apps / "videopoker/poker.c"
    text = between(source, "/* Functions that recognize winning hands */", "void poker_draw_callback")

    def like(ranks, suits):
        cards = [f"{rank}{suit}" for rank, suit in zip(ranks, suits)]
        chance.shuffle(cards)
        return cards

    hands = []
    for low in range(10):
        ranks = (RANKS + ["A"])[low : low + 5]
        hands.append(like(ranks, chance.choice("SHCD") * 5))
        hands.append(like(ranks, "SHCDS"))
    for rank, other, third in [chance.sample(RANKS, 3) for _ in range(30)]:
        hands += [like([rank] * 4 + [other], "SHCDS"), like([rank] * 3 + [other] * 2, "SHCSH")]
        hands += [like([rank] * 2 + [other] * 2 + [third], "SHCSD")]
    # Around the corner is no straight.
    hands += [like(["Q", "K", "A", "2", "3"], "SHCDS"), like(["K", "A", "2", "3", "4"], "SSSSS")]
    hands += [like(chance.sample(RANKS, 5), chance.choice("SHCD") * 5) for _ in range(20)]
    hands += [like([rank] * 2 + chance.sample([one for one in RANKS if one != rank], 3), "SHCDS") for rank in RANKS]
    hands += [chance.sample(PACK, 5) for _ in range(150)]

    with tempfile.TemporaryDirectory() as place:
        program = build(place, "videopoker", {"videopoker_rules.c": text})
        answers = [ask(program, [f"{game} {' '.join(hand)}" for hand in hands]) for game in range(2)]
        everything = ask(program, ["all 0", "all 1"])

    more = "tools/codes/videopoker.c says how."
    out = [COMMENT.format(what="What hands of Video Poker are, and how many times the bet they pay.", more=more)]
    for name, game, counts in zip(["Jacks or Better", "Tens or Better"], answers, everything, strict=True):
        out.append(f"\n[{name}]\n")
        out += [f"{answer.replace('|', ' ')}: {' '.join(hand)}\n" for hand, answer in zip(hands, game, strict=True)]
        out.append(f"\n[how many of each, {name}]\n")
        out += [f"{count.replace('=', ': ')}\n" for count in counts.split("|")]
    (folder / "videopoker.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    record_blackjack(apps, folder)
    record_solitaire(apps, folder)
    record_videopoker(apps, folder)
