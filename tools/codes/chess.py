#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/chess.golden, which our Chess follows.

    tools/codes/chess.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. chess.c asks the engine of the app, and says how. A position is

    fen, saved    as it is read, and as the app writes it
    is, worth     normal, check, mate, stalemate or dead, and the number that the engine gives it
    moves         all that are allowed, with q where a pawn becomes a queen
    chooses       a level, a seed for chance, and the move that it takes

and a game is where it starts, with the levels of White and of Black, a seed, its moves, and how it ends. The engine only
sees that a game repeats when the same two moves come again and again. Ours sees it in every way, so these games are cut
before that makes a difference. It takes five minutes.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# Positions and games of Momentum's Chess. tools/codes/chess.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""
START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
POSITIONS = {
    "start": START,
    "both sides may castle": "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "castling through a check": "r3k2r/8/8/8/8/8/6p1/R3K2R w KQkq - 0 1",
    "castling out of a check": "r3k2r/8/8/8/4R3/8/8/R3K2R b KQkq - 0 1",
    "a rook moved": "r3k2r/8/8/8/8/8/8/R3K2R b Qk - 3 9",
    "in passing": "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
    "in passing would open the king": "8/8/8/K2pP2r/8/8/8/4k3 w - d6 0 2",
    "in passing for black": "4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1",
    "pinned": "4k3/8/8/8/4r3/8/4N3/4K3 w - - 0 1",
    "two checks at once": "4k3/8/8/8/1b2r3/8/3N4/4K2R w K - 0 1",
    "a pawn takes and is a queen": "1n2k3/P1P5/8/8/8/8/5p2/4K1N1 w - - 0 1",
    "black gets a queen": "4k3/8/8/8/8/8/p4p2/1N1K4 b - - 0 1",
    "a mate of fools": "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
    "mate in one": "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
    "mate in two": "r2qkb1r/pp2nppp/3p4/2pNN1B1/2BnP3/3P4/PPP2PPP/R2bK2R w KQkq - 1 1",
    "stalemate": "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
    "only kings": "8/8/4k3/8/8/3K4/8/8 w - - 0 1",
    "a king and a bishop": "8/8/4k3/8/8/3K1B2/8/8 b - - 0 1",
    "bishops of one color": "8/8/2b1k3/8/8/3K1B2/8/8 b - - 0 1",
    "bishops of two colors": "8/8/3bk3/8/8/3K1B2/8/8 b - - 0 1",
    "pawns race": "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "a queen hangs": "rnb1kbnr/pppp1ppp/8/4p1q1/3P4/5N2/PPP1PPPP/RNBQKB1R w KQkq - 2 4",
}
GAMES = [
    (START, 1, 1, 1, 110),
    (START, 1, 1, 2, 110),
    (START, 2, 1, 3, 110),
    (START, 1, 2, 4, 110),
    (START, 3, 2, 5, 73),
    (START, 3, 3, 6, 110),
    ("8/8/8/4k3/8/8/4P3/4K2R w K - 0 1", 2, 1, 7, 110),
    ("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", 3, 3, 8, 23),
    ("4k3/pppppppp/8/8/8/8/PPPPPPPP/4K3 w - - 0 1", 2, 2, 9, 110),
]


class Engine:
    """A program that answers each line with a line."""

    def __init__(self, program):
        self.running = subprocess.Popen([program], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(self, what):
        self.running.stdin.write(f"{what}\n")
        self.running.stdin.flush()
        return self.running.stdout.readline().strip()


def main(apps, folder):
    with tempfile.TemporaryDirectory() as place:
        program = Path(place) / "chess"
        source = Path(__file__).with_name("chess.c")
        subprocess.run(["gcc", "-std=gnu11", "-O2", "-w", f"-I{apps / 'chess/chess'}", source, "-o", program], check=True)
        engine = Engine(program)
        out = [COMMENT]
        met = {f"by chance {seed}": engine.ask(f"wander {seed} {10 + 7 * seed}") for seed in range(1, 25)}
        for name, fen in (POSITIONS | met).items():
            if fen == "over":
                continue
            kind, worth, moves, saved = engine.ask(f"look {fen}").split(";")
            out.append(f"\n[{name}]\nfen: {fen}\nsaved: {saved}\nis: {kind}\nworth: {worth}\nmoves: {moves.strip()}\n")
            if kind in ("normal", "check"):
                for level in (1, 2, 3):
                    for seed in (7, 2026):
                        out.append(f"chooses: {level} {seed} {engine.ask(f'choose {level} {seed} {fen}')}\n")
        for at, (fen, white, black, seed, plies) in enumerate(GAMES, 1):
            moves, end = engine.ask(f"play {white} {black} {seed} {plies} {fen}").split(";")
            out.append(f"\n[game {at}]\nstart: {fen}\nlevels: {white} {black}\nseed: {seed}\nplayed: {moves.strip()}\n")
            out.append(f"ends: {end}\n")
        engine.running.stdin.close()
    (folder / "chess.golden").write_text("".join(out))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
