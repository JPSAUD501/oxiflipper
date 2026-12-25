#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what the calculators of Momentum answer, for crates/golden/recorded/apps.

    python3 -I tools/codes/calculators.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4. It needs
gcc, and nothing else. From each source it takes the part that works numbers out, and calculators.c asks it.
"""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/calculators.py, from Momentum-Apps 85b0cdb.
"""
MODES = {1: "DEC BIN", 2: "DEC HEX", 4: "HEX BIN", 5: "HEX DEC", 6: "BIN DEC", 7: "BIN HEX"}
UNITS = ["DEC", "HEX", "BIN", "C", "F", "K", "km", "m", "cm", "mi", "ft", "in", "deg", "rad"]
EIGHTHS = [".125", ".25", ".375", ".5", ".625", ".75", ".875"]
KINDS = [UNITS[:3], UNITS[3:6], UNITS[6:12], UNITS[12:]]


def between(text, start, end):
    """From the start up to the end, which is not in it."""
    at = text.index(start)
    return text[at : text.index(end, at)]


def function(text, start):
    return between(text, start, "\n}\n") + "\n}\n"


def plain(path):
    """A source without what it includes."""
    return "\n".join(line for line in path.read_text().splitlines() if not line.startswith("#include")) + "\n"


def ask(name, part, questions, *more):
    """What the program answers to each line."""
    with tempfile.TemporaryDirectory() as place:
        (Path(place) / "part.c").write_text(part)
        source, program = Path(__file__).with_name("calculators.c"), Path(place) / "program"
        flags = ["-std=gnu11", "-O1", "-w", f"-D{name}", f"-I{place}"]
        subprocess.run(["gcc", *flags, source, *more, "-lm", "-o", program], check=True)
        text = "".join(f"{question}\n" for question in questions)
        answers = subprocess.run([program], input=text, capture_output=True, check=True, text=True).stdout.splitlines()
    return list(zip(questions, answers, strict=True))


def write(path, what, cases):
    out = [COMMENT.format(what=what)]
    for name, fields in cases:
        out.append(f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields))
    path.write_text("".join(out))


def formula(chance, depth):
    """One that anybody would type, without two powers in a row or a sign before one: see `ORDER`.

    The app reads a number with half of the digits that it works with. Eighths are exact in both.
    """

    def number():
        whole = chance.choice(["", "0", str(chance.randint(1, 9)), str(chance.randint(10, 9999))])
        return whole if whole and chance.random() < 0.6 else f"{whole or 0}{chance.choice(EIGHTHS)}"

    def value(depth):
        kind = chance.random() if depth else 0
        if kind < 0.45:
            return number()
        if kind < 0.7:
            return f"({formula(chance, depth - 1)})"
        if kind < 0.8:
            return chance.choice(["pi", "e"])
        if kind < 0.95:
            one = chance.choice("sqrt sin cos tan atan asin acos sinh cosh tanh ln log exp abs floor ceil".split())
            return f"{one}({value(depth - 1)})"
        if chance.random() < 0.5:
            return f"atan2({value(depth - 1)},{value(depth - 1)})"
        return f"{chance.choice(['ncr', 'npr'])}({chance.randint(3, 9)},{chance.randint(0, 3)})"

    parts = [value(depth)]
    if chance.random() < 0.2:
        parts[0] = f"{number()}^{chance.randint(2, 4)}"
    for _ in range(chance.randint(1, 3)):
        parts.append(chance.choice("+-*/%") + value(depth))
    return "".join(parts)


# Where the app and TinyExpr are at their edges.
EDGES = "1+0.05 1-1 1/2 4.35*100 0.1+0.2-0.3 1/0 0/0 5%0 sqrt(-1) ln(0) 99^999 fac(5) fac(12) ncr(5,2) npr(5,2)"
ORDER = "-2^2 2^3^2 2^-1 2*-3 -3*2 7%4 -7%4 2-3-4 100/10/5 100/10*5 2+3*4 2*3%4"


def record_calculator(apps, folder):
    chance = random.Random(2026)
    source = (apps / "calculator/calculator.c").read_text()
    state = between(source, "typedef struct {\n    short x;", "char getKeyAtPosition")
    part = state + function(source, "void calculate(Calculator* calculator_state) {")
    questions = EDGES.split() + ORDER.split()
    while len(questions) < 400:
        question = formula(chance, 2)
        if len(question) <= 40 and question not in questions:
            questions.append(question)
    tiny = apps / "calculator"
    answers = ask("CALCULATOR", part, questions, f"-I{tiny}", tiny / "tinyexpr.c")
    cases = []
    for at, (question, answer) in enumerate(answers):
        value, shows = answer.split(" ", 1)
        fields = [("formula", question), ("value", value)] + [("shows", shows)] * (shows != "-")
        cases.append((f"formula {at}", fields))
    what = "Formulas, what TinyExpr gives for them, and what the app shows of that."
    write(folder / "calculator.golden", what, cases)


def record_programmercalc(apps, folder):
    chance = random.Random(2026)
    app = apps / "programmer_calculator"
    part = plain(app / "calculator_state.h") + plain(app / "calculation_logic.c")
    questions = []
    for mode, bases in MODES.items():
        base = bases.split()[0]
        spell = {"DEC": "{}", "HEX": "{:X}", "BIN": "{:b}"}[base].format
        most = {"DEC": 10**16 - 1, "HEX": 2**64 - 1, "BIN": 2**16 - 1}[base]
        values = [0, 1, 2, 9, 10, 15, 16, 255, 256, 65535, 2**32 - 1, 2**32, 2**35 - 1, 2**35, most]
        values += [chance.randrange(2 ** chance.randint(1, 64)) for _ in range(40)]
        questions += [f"{mode} {spell(value)}" for value in dict.fromkeys(values) if value <= most]
    cases = []
    for at, (question, answer) in enumerate(ask("PROGRAMMERCALC", part, questions)):
        mode, typed = question.split()
        cases.append((f"number {at}", [("bases", MODES[int(mode)]), ("typed", typed), ("shows", answer)]))
    write(folder / "programmercalc.golden", "Whole numbers from one base to another. An answer may be only Error.", cases)


def record_multi_converter(apps, folder):
    chance = random.Random(2026)
    app = apps / "multi_converter"
    names = ["multi_converter_definitions.h", "multi_converter_units.h", "multi_converter_units.c"]
    questions = []
    for kind in KINDS:
        for one in kind:
            for other in kind:
                if one == other:
                    continue
                for _ in range(6):
                    if one in ("DEC", "HEX", "BIN"):
                        # More than nine digits are more than it has memory for.
                        most = 2**9 if "BIN" in (one, other) else 10**8
                        typed = {"DEC": "{}", "HEX": "{:X}", "BIN": "{:b}"}[one].format(chance.randrange(1, most))
                    else:
                        typed = str(round(10 ** chance.uniform(-1, 5), chance.randint(0, 3)))[:9]
                        if one in ("C", "F") and chance.random() < 0.3:
                            typed = f"-{chance.randint(1, 200)}.{chance.randint(0, 9)}"
                    questions.append((one, other, typed))
    questions += [("DEC", "HEX", "0"), ("C", "F", "0"), ("K", "C", "0"), ("cm", "km", "1"), ("F", "C", "-500")]
    lines = [f"{UNITS.index(one)} {UNITS.index(other)} {typed}" for one, other, typed in questions]
    answers = ask("MULTI_CONVERTER", "".join(plain(app / name) for name in names), lines)
    cases = []
    for at, ((one, other, typed), (_, answer)) in enumerate(zip(questions, answers, strict=True)):
        cases.append((f"unit {at}", [("units", f"{one} {other}"), ("typed", typed), ("shows", f'"{answer.strip()}"')]))
    write(folder / "multi-converter.golden", "Numbers from one unit to another, cut to nine letters by the app.", cases)


def record_resistors(apps, folder):
    chance = random.Random(2026)
    app = apps / "resistance_calculator/src"
    # The index of the band that is the multiplier, for each number of bands.
    multiplier = {3: 2, 4: 2, 5: 3, 6: 3}
    questions = []
    for count, at in multiplier.items():
        for color in range(12):
            for _ in range(3):
                digits = [chance.randrange(10) for _ in range(at)]
                # All that the app lets a tolerance and a coefficient be.
                tolerance = [1 + color % 8 if color < 8 else color % 2 + 10] if count > 3 else []
                coefficient = [chance.choice([1, 2, 3, 4, 6, 7])] if count == 6 else []
                questions.append(" ".join(map(str, [count, *digits, color, *tolerance, *coefficient])))
    cases = []
    part = plain(app / "resistor_logic.h") + plain(app / "resistor_logic.c")
    for at, (question, answer) in enumerate(ask("RESISTORS", part, questions)):
        count, *colors = question.split()
        value, tolerance, coefficient = answer.split("|")
        fields = [("bands", count), ("colors", " ".join(colors)), ("value", f'"{value.strip()}"')]
        fields += [("tolerance", tolerance.strip()), ("coefficient", coefficient.strip())]
        cases.append((f"resistor {at}", fields))
    write(folder / "resistors.golden", "Resistors by the colors of their bands, where black is 0 and silver is 11.", cases)


def record_voltcalc(apps, folder):
    chance = random.Random(2026)
    source = (apps / "voltage_calculator/voltcalc_app.c").read_text()
    part = function(source, "void decimal_substitute(char *old) {") + function(source, "void calculate_values(")
    questions = ["5 0 0", "0 0 0", "1 2 3", "0 3 0_02", "10 3 0", "0_001 1000 0"]
    for unknown in range(3):
        for _ in range(40):
            typed = [str(round(10 ** chance.uniform(-2, 4), 3)).replace(".", "_") for _ in range(3)]
            typed[unknown] = "0"
            questions.append(" ".join(typed))
    cases = []
    for at, (question, answer) in enumerate(ask("VOLTCALC", part, questions)):
        cases.append((f"circuit {at}", [("typed", question.replace("_", ".")), ("shows", answer)]))
    what = "Voltage, resistance and current, where 0 is one that is not known, and all three as the app shows them."
    write(folder / "voltcalc.golden", what, cases)


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    for record in [record_calculator, record_programmercalc, record_multi_converter, record_resistors, record_voltcalc]:
        record(apps, folder)
