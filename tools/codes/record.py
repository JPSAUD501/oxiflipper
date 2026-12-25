#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps, which our external apps are compared with.

    python3 -m venv venv && venv/bin/pip install zxing-cpp==3.2.2 segno==1.6.6 numpy==2.5.5
    venv/bin/python tools/codes/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed for what is asked of its own source: the QR library, CODE-39, Tetris, Caesar Cipher, Password Generator, Combo
Cracker, Key Copier and FlipCrypt.

Nothing here is made by us alone. The QR codes are drawn by the library of Momentum's app, and how much fits is what
segno says. The bars of EAN and UPC are drawn by zxing. Those of CODE-39 are what the loader of Momentum's app gives, and
those of the others are put together here from its tables. Then zxing reads every code and has to find the text in it.
The games are played by the rules of Momentum's Tetris, and the rest is what the other five apps work out.
"""

import bisect
import functools
import importlib.metadata
import itertools
import random
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy
import segno
import zxingcpp

MODES = ["numbers", "capitals", "bytes"]
LEVELS = ["low", "medium", "quartile", "high"]
CAPITALS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"
ZXING = importlib.metadata.version("zxing-cpp")
COMMENT = """# {what}
# Made by tools/codes/record.py, from Momentum-Apps 85b0cdb.{more}
"""
READ = f" zxing {ZXING} reads the text in each of them."


def quote(text):
    """As crates/golden reads it. A letter past ASCII is its one byte in Latin-1."""
    plain = text.replace("\\", "\\\\").replace('"', '\\"')
    return '"' + "".join(letter if " " <= letter <= "~" else f"\\x{ord(letter):02X}" for letter in plain) + '"'


def cut(place, name, source, *parts):
    """Keeps these parts of an app, each from one text to the next one, without what it wants from the firmware."""
    kept = [source[source.index(start) : source.index(end, source.index(start))] for start, end in parts]
    lines = [line for part in kept for line in part.splitlines() if not line.startswith("#include")]
    (Path(place) / name).write_text("\n".join(lines) + "\n")


def build(place, source, *more):
    program = Path(place) / "program"
    here = Path(__file__).with_name(source)
    subprocess.run(["gcc", "-std=gnu11", "-O1", "-w", here, *more, "-o", program], check=True)
    return program


def ask(program, lines, *more):
    text = "".join(f"{line}\n" for line in lines).encode("latin-1")
    return subprocess.run([program, *more], input=text, capture_output=True, check=True).stdout.decode().splitlines()


def read(dots, format, text):
    """The dots as a picture, with a clear edge, to a reader that nobody here wrote."""
    picture = numpy.pad(numpy.array(dots, dtype=numpy.uint8), 12)
    picture = 255 - 255 * picture.repeat(4, axis=0).repeat(4, axis=1)
    found = [code.text for code in zxingcpp.read_barcodes(picture, formats=format)]
    assert found == [text], f"{format} with {text!r} is read as {found}"


def fits(mode, version, level, count):
    options = {"mode": ["numeric", "alphanumeric", "byte"][mode], "error": "LMQH"[level], "boost_error": False}
    try:
        segno.make("7" * count, version=version, micro=False, **options)
    except segno.DataOverflowError:
        return False
    return True


@functools.cache
def room(mode, version, level):
    """How many letters fit, as segno has it."""
    return bisect.bisect_left(range(1, 1000), True, key=lambda count: not fits(mode, version, level, count))


def record_qr(apps, folder):
    questions = []
    for version in range(1, 12):
        for level in range(4):
            mode = (version + level) % 3
            letters = ["0123456789", CAPITALS, "The gate at 7 is open, and nobody knows? [~] "][mode]
            most = room(mode, version, level)
            # Full, or a little less, so that every way to end a text is there.
            length = most - (version * level) % 4
            text = (letters * (length // len(letters) + 1))[version : version + length]
            text = text.ljust(length, "7").strip().ljust(length, "7")
            questions.append((mode, version, level, text))
    questions += [(0, 1, 3, "7"), (1, 1, 0, "WIFI:"), (2, 4, 1, "https://flipperzero.one"), (2, 11, 0, "a")]
    # Four bytes that are no UTF-8. A reader takes them for Latin-1.
    questions.append((2, 1, 3, "Jos\xe9"))

    with tempfile.TemporaryDirectory() as place:
        theirs = apps / "qrcode"
        program = build(place, "qr.c", f"-I{theirs}", theirs / "qrcode.c")
        answers = ask(program, [f"{mode} {version} {level} {text}" for mode, version, level, text in questions])

    out = [COMMENT.format(what="QR codes, and how many letters fit in one of each version.", more=READ)]
    for mode, name in enumerate(MODES):
        for level, level_name in enumerate(LEVELS):
            most = " ".join(str(room(mode, version, level)) for version in range(1, 12))
            out.append(f"\n[room {name} {level_name}]\nletters: {most}\n")
    for (mode, version, level, text), answer in zip(questions, answers, strict=True):
        rows = [int(row, 16) for row in answer.split()]
        read([[row >> x & 1 for x in range(len(rows))] for row in rows], zxingcpp.BarcodeFormat.QRCode, text)
        name = f"{MODES[mode]} {version} {LEVELS[level]} {len(text)}"
        out.append(f"\n[{name}]\nmode: {MODES[mode]}\nversion: {version}\nlevel: {LEVELS[level]}\n")
        out.append(f"text: {quote(text)}\nrows: {answer}\n")
    (folder / "qr.golden").write_text("".join(out))


def table(apps, name):
    lines = (apps / "barcode_gen/barcode_encoding_files" / name).read_text().splitlines()
    pairs = [line.rsplit(": ", 1) for line in lines if ": " in line and not line.startswith("# ")]
    return dict(pairs)


def alternate(widths):
    """Bars and spaces by turns, three dots for a wide one."""
    return "".join(("0" if at % 2 else "1") * (3 if width == "1" else 1) for at, width in enumerate(widths))


def chunks(text, size):
    return [text[at : at + size] for at in range(0, len(text), size)]


def record_barcodes(apps, folder):
    Format = zxingcpp.BarcodeFormat
    cases = []

    for name, format, codes in [
        ("UPC-A", Format.UPCA, ["012345678905", "998877665544", "036000291452"]),
        ("EAN-8", Format.EAN8, ["96385074", "01234565", "73513537"]),
        ("EAN-13", Format.EAN13, [f"{first}12345678901" for first in range(10)] + ["7891234567895"]),
    ]:
        for code in codes:
            digits = code[: {"UPC-A": 11, "EAN-8": 7, "EAN-13": 12}[name]]
            weights = [3 if (len(digits) - at) % 2 else 1 for at in range(len(digits))]
            check = -sum(int(digit) * weight for digit, weight in zip(digits, weights)) % 10
            whole = f"{digits}{check}"
            drawn = zxingcpp.create_barcode(whole, format).to_image(scale=1, add_quiet_zones=False, add_hrt=False)
            row = numpy.array(drawn)[0]
            cases.append((name, format, whole, "".join("1" if dot == 0 else "0" for dot in row)))

    letters = "".join(letter for letter in table(apps, "code39_encodings.txt") if letter != "*")
    code_39 = [text.strip() or "0" for text in chunks(letters, 9)]
    # A file may have the stars that begin and end the code, or leave them to the app.
    stars = ["ABC", "*ABC*", "*ABC", "ABC*"]
    with tempfile.TemporaryDirectory() as place:
        source = (apps / "barcode_gen/barcode_validator.c").read_text()
        loader = "void code_39_loader" + source.split("void code_39_loader")[1].split("\n}\n")[0] + "\n}\n"
        (Path(place) / "code_39_loader.c").write_text(loader)
        program = build(place, "code39.c", f"-I{place}")
        encodings = apps / "barcode_gen/barcode_encoding_files/code39_encodings.txt"
        answers = ask(program, code_39 + stars, encodings)
    drawn = ["0".join(alternate(letter) for letter in chunks(answer, 9)) for answer in answers]
    drawn = [("CODE-39", Format.Code39, text, dots) for text, dots in zip(code_39 + stars, drawn, strict=True)]
    cases += drawn[: len(code_39)]

    codabar = table(apps, "codabar_encodings.txt")
    middle = "".join(letter for letter in codabar if letter not in "ABCD")
    for text in [f"A{middle[:8]}B", f"C{middle[8:]}D", "D40156A", "B1234C"]:
        cases.append(("Codabar", Format.Codabar, text, "0".join(alternate(codabar[letter]) for letter in text)))

    # The file of the 128 has the number of each letter, and the one of the 128C has the bars of each number up to 105.
    pairs = table(apps, "code128c_encodings.txt")
    numbers = {letter: int(number) for letter, number in table(apps, "code128_encodings.txt").items()}
    bars = {int(number): bars for number, bars in pairs.items()}
    stop = "1100011101011"

    def code_128(start, values):
        check = (start + sum(at * value for at, value in enumerate(values, 1))) % 103
        return "".join(bars[value] for value in [start, *values, check]) + stop

    letters = "".join(chr(code) for code in range(33, 127))
    for text in [*chunks(letters, 12), "two words"]:
        cases.append(("CODE-128", Format.Code128, text, code_128(104, [numbers.get(l, ord(l) - 32) for l in text])))
    for text in chunks("".join(f"{number:02}" for number in range(100)), 20):
        values = [int(pair) for pair in chunks(text, 2)]
        cases.append(("CODE-128C", Format.Code128, text, code_128(105, values)))

    cases += drawn[len(code_39) :]

    out = [COMMENT.format(what="Barcodes, from the first bar to the last: a 1 is dark.", more=READ)]
    for at, (name, format, text, dots) in enumerate(cases):
        # To the reader a UPC-A is an EAN-13 that starts with 0, which it is, and the stars are not in the text.
        seen = {"UPC-A": f"0{text}", "CODE-39": text.strip("*")}.get(name, text)
        read([[int(dot) for dot in dots]] * 20, format, seen)
        out.append(f"\n[{name} {at}]\ntype: {name}\ntext: {quote(text)}\nbars: {dots}\n")
    (folder / "barcode.golden").write_text("".join(out))


def record_tetris(apps, folder):
    chance = random.Random(2026)

    def bags(count):
        return "".join("".join(chance.sample("0123456", 7)) for _ in range(count))

    def cost(answer):
        """How bad a field is for who wants to go on. The rows where the next piece is do not count."""
        if answer.endswith("broken"):
            return 1e9
        _, lines, _, is_over, *rows = answer.split()
        rows = [int(row, 16) for row in rows][2:]
        columns = [[row >> x & 1 for row in rows] for x in range(10)]
        heights = [len(column) - column.index(1) if 1 in column else 0 for column in columns]
        holes = sum(height - sum(column) for height, column in zip(heights, columns))
        steps = sum(abs(one - other) for one, other in itertools.pairwise(heights))
        return 1e6 * int(is_over) + 0.5 * sum(heights) + 4 * holes + 0.4 * steps - 3 * int(lines)

    with tempfile.TemporaryDirectory() as place:
        source = (apps / "tetris/tetris_game.c").read_text().split("int32_t tetris_game_app")[0]
        rules = "\n".join(line for line in source.splitlines() if not line.startswith("#include"))
        (Path(place) / "tetris_rules.c").write_text(rules)
        program = build(place, "tetris.c", f"-I{place}")

        games = []
        # Someone who wants to win, so that rows go away and the pieces get faster.
        for _ in range(3):
            pieces, moves = bags(30), ""
            for _ in range(120):
                ways = [
                    moves + "vv" + "@" * turns + side * far + "!"
                    for turns in range(4)
                    for side in "<>"
                    for far in range(6)
                ]
                answers = ask(program, [f"{pieces} {way}" for way in ways])
                best = min(range(len(ways)), key=lambda at: cost(answers[at]))
                moves = answers[best].split()[0]
            games.append((pieces, moves))
        # Someone who presses anything.
        for _ in range(40):
            games.append((bags(6), "".join(chance.choices("<>@v", [3, 3, 2, 4], k=600))))
        answers = ask(program, [f"{pieces} {moves}" for pieces, moves in games])

    out = [COMMENT.format(what="Games of Tetris. tools/codes/tetris.c says what is in the lines.", more="")]
    for at, ((pieces, _), answer) in enumerate(zip(games, answers, strict=True)):
        if not answer.endswith("broken"):
            moves, lines, pace, is_over, *rows = answer.split()
            out.append(f"\n[game {at}]\npieces: {pieces}\nmoves: {moves}\nlines: {lines}\npace: {pace}\n")
            out.append(f"over: {is_over}\nrows: {' '.join(rows)}\n")
    (folder / "tetris.golden").write_text("".join(out))


def record_caesar(apps, folder):
    printable = "".join(map(chr, range(32, 127)))
    texts = [printable[:48], printable[48:], "The gate opens at 7, in 3 days.", "a", "WKH_JDWH", "x" * 64]
    source = (apps / "caesarcipher/caesar_cipher.c").read_text()
    with tempfile.TemporaryDirectory() as place:
        cut(place, "caesar_rules.c", source, ("static void string_to_uppercase", "static void text_input_callback"))
        answers = chunks(ask(build(place, "caesar.c", f"-I{place}"), texts), 25)
    out = [COMMENT.format(what="Texts, and each of them with the 25 shifts, from the first to the last.", more="")]
    for at, (text, shifted) in enumerate(zip(texts, answers, strict=True)):
        out.append(f"\n[text {at}]\ntext: {quote(text)}\n")
        out += [f"shifted: {quote(line)}\n" for line in shifted]
    (folder / "caesar.golden").write_text("".join(out))


def record_passwords(apps, folder):
    parts = [("#define PASSGEN_MAX_LENGTH", "const NotificationSequence"), ("typedef struct {", "void state_free")]
    parts += [("void build_alphabet", "PassGen* state_init"), ("void generate", "void update_password")]
    with tempfile.TemporaryDirectory() as place:
        cut(place, "passgen_rules.c", (apps / "passgen/passgen.c").read_text(), *parts)
        # A char has no sign on the chip of the Flipper.
        answers = ask(build(place, "passgen.c", f"-I{place}", "-funsigned-char"), [])
    out = [COMMENT.format(what="The letter that each random byte gives in a password. A space is a new byte.", more="")]
    for answer in answers:
        name, letters = answer.split(" ", 1)
        out.append(f"\n[{name}]\nletters: {quote(letters)}\n")
    (folder / "passwords.golden").write_text("".join(out))


def record_combinations(apps, folder):
    # Each of the 1600 pairs of grooves once, and each resistance with 20 of them.
    pairs = [(first, second) for first in range(40) for second in range(40)]
    random.Random(2026).shuffle(pairs)
    questions = [(*pair, at % 80) for at, pair in enumerate(pairs)]
    source = (apps / "combo_cracker/combo_cracker.c").read_text()
    with tempfile.TemporaryDirectory() as place:
        parts = [("#define MAX_VALUES", "typedef enum {"), ("typedef enum _ComboLockType", "/**\n * @brief      callback")]
        cut(place, "combo_rules.c", source, *parts)
        program = build(place, "combo.c", f"-I{place}")
        numbers, halves, letters, quarters = ask(program, ["labels"])
        answers = ask(program, [" ".join(map(str, question)) for question in questions])
    out = [COMMENT.format(what="Padlocks: the resistance, two grooves with the third numbers, and the rest.", more="")]
    out.append(f"\n[labels]\nnumbers: {numbers}\nhalves: {halves}\nletters: {letters}\nquarters: {quarters}\n")
    for resistance in range(80):
        found = [(pair, answer.split(",")) for (*pair, felt), answer in zip(questions, answers) if felt == resistance]
        # The grooves only change the third number.
        [(first, seconds)] = {(first, seconds) for _, (first, seconds, _) in found}
        out.append(f"\n[resistance {resistance}]\nfirst: {first}\nseconds:{seconds}\n")
        out += [f"thirds: {one} {other},{thirds}\n" for (one, other), (_, _, thirds) in found]
    (folder / "combinations.golden").write_text("".join(out))


def record_keys(apps, folder):
    chance = random.Random(2026)
    theirs = apps / "key_copier"
    parts = [
        ("static void key_copier_file_saver", "static void key_copier_view_save_callback"),
        ("static void key_copier_view_measure_draw_callback", "static void manufacturer_selected_callback(void* context,"),
    ]
    with tempfile.TemporaryDirectory() as place:
        source = (theirs / "key_copier.h").read_text() + (theirs / "key_copier.c").read_text()
        cut(place, "key_copier_rules.c", source, ("#define TAG", "#include"), *parts)
        program = build(place, "keys.c", f"-I{place}", f"-I{theirs}", theirs / "key_formats.c", "-lm")

        def answers(lines):
            return "\n".join(ask(program, lines)).strip("\n").split("\n\n")

        count = int((theirs / "key_formats.h").read_text().split("#define FORMAT_NUM ")[1].split()[0])
        formats = answers([f"format {at}" for at in range(count)])
        asked = []
        for at, text in enumerate(formats):
            table = dict(line.split(": ", 1) for line in text.splitlines())
            pins, least, most, apart = (int(table[key]) for key in ["pins", "from", "to", "neighbors"])
            # Someone who goes to every end, and someone who presses anything.
            asked.append(f"play {at} L{'D' * 12}{'RU' * pins}{'D' * 12}{'L' * 3}{'U' * 12}")
            asked += [f"play {at} {''.join(chance.choices('LRUD', [2, 3, 2, 4], k=120))}" for _ in range(6)]
            # A key with one cut has it whole. In the others the cuts take a part of each other.
            keys = [[cut if pin == cut % pins else least for pin in range(pins)] for cut in range(least, most + 1)]
            for _ in range(4):
                key = [chance.randint(least, most)]
                while len(key) < pins:
                    key.append(chance.randint(max(least, key[-1] - apart), min(most, key[-1] + apart)))
                keys.append(key)
            asked += [f"draw {at} {'-'.join(map(str, key))}" for key in keys]
            asked.append(f"save {at} {'-'.join(map(str, keys[-1]))}")
        given = answers(asked)

    out = [COMMENT.format(what="Metal keys. tools/codes/keys.c says what is in the lines.", more="")]
    for at, text in enumerate(formats):
        out.append(f"\n[format {at}]\n{text}\n")
        for question, answer in zip(asked, given, strict=True):
            what, index, rest = question.split()
            if int(index) == at:
                told = quote(answer + "\n") if what == "save" else answer.strip().replace("\n", ", ")
                out.append(f"{what}: {rest}, {told}\n")
    (folder / "keys.golden").write_text("".join(out))


def record_flip_crypt(apps, folder):
    chance = random.Random(2026)
    printable = "".join(map(chr, range(32, 127)))
    letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
    sentence = "The gate at 7 is open, and nobody knows Jazz? [~]"

    def some(alphabet, count):
        # Neither end is a space, so that a reader of the file sees all of it.
        return "x" + "".join(chance.choices(alphabet, k=count - 2)) + "x" if count > 2 else "x" * count

    def word(count):
        return "".join(chance.choices(letters, k=count))

    texts = [sentence, "a", "Hi", *(some(printable, count) for count in [17, 60, 254])]
    # What decides how a hash ends is how far the text is from a whole block, of 16, 32, 64 or 128 bytes.
    sizes = [1, 3, 4, 7, 8, 15, 16, 17, 31, 32, 33, 55, 56, 57, 63, 64, 65, 111, 112, 113, 119, 120, 127, 128, 129, 254]

    questions = []
    for method in ["blake2s", "fnv-1a", "md2", "md5", "murmurhash3", "sha-1", "sha-224", "sha-256", "sha-384", "sha-512"]:
        questions += [(method, "to", "", some(printable, size)) for size in sizes]
    questions += [("xxhash64", "to", "", some(printable, size)) for size in sizes]
    questions += [("siphash", "to", some(printable, 16), some(printable, size)) for size in sizes]

    there_and_back = [(method, "", text) for method in ["atbash", "rot13", "base32", "base58", "base64"] for text in texts]
    there_and_back += [("base64", "", "x" * size) for size in range(3, 9)] + [("base32", "", "x" * size) for size in range(3, 9)]
    there_and_back += [("caesar", str(shift), sentence) for shift in range(1, 27)]
    # The app has every odd number but 13 for the first key, and 1 to 30 for the second. Over 26 it does not read all of
    # its own texts again.
    there_and_back += [("affine", f"{one} {chance.randint(1, 26)}", sentence) for one in range(1, 26, 2) if one != 13]
    questions += [("affine", "to", f"{one} {two}", sentence) for one, two in [(1, 27), (5, 30), (25, 28)]]
    # Letters only: a key with anything else gives letters that are none.
    for method in ["vigenere", "beaufort", "porta"]:
        there_and_back += [(method, word(size), text) for size, text in zip([1, 2, 5, 9, 25, 63], texts)]
    there_and_back += [("aes-128", some(printable, 16), text[:128]) for text in texts]
    there_and_back += [("rc4", some(printable, size), text) for size, text in zip([1, 2, 5, 16, 40, 63], texts)]
    there_and_back += [("rail-fence", str(rails), text) for rails in range(2, 27) for text in [sentence, "Hello"]]
    # It only reads these again when the text fills the whole of the rod.
    questions += [("scytale", "to", str(turns), text) for turns in range(2, 10) for text in [sentence, "Hello"]]
    there_and_back += [("scytale", str(turns), some(printable, turns * 7)) for turns in range(2, 10)]
    # Playfair and Polybius have no J, and leave out all that is not a letter.
    there_and_back += [("playfair", word(size), text) for size, text in zip([1, 7, 12, 25, 18, 24], texts)]
    there_and_back += [("playfair", "Jumping", "balloon"), ("playfair", "monarchy", "xx"), ("polybius", "", sentence)]
    there_and_back += [("polybius", "", text) for text in texts[1:]]
    questions += [("baconian", "to", "", text) for text in texts]
    there_and_back += [("baconian", "", word(size)) for size in [1, 26, 50]]

    with tempfile.TemporaryDirectory() as place:
        theirs = apps / "flip_crypt"
        # One of its files asks for the firmware, and takes nothing from it.
        (Path(place) / "furi.h").write_text("")
        used = "aes affine atbash baconian beaufort caesar playfair polybius porta railfence rc4 rot13 scytale vigenere"
        sources = [theirs / "ciphers" / f"{name}.c" for name in used.split()]
        sources += [*sorted((theirs / "hashes").glob("*.c")), *sorted((theirs / "encoders").glob("*.c"))]
        program = build(place, "flip_crypt.c", f"-I{theirs}", f"-I{place}", *sources, "-lm")

        def answer(questions):
            answers = ask(program, ["\t".join(question) for question in questions])
            return [bytes.fromhex(line).decode("latin-1") for line in answers]

        questions += [(method, "to", key, text) for method, key, text in there_and_back]
        answers = answer(questions)
        back = [(method, "from", key, coded) for (method, _, key, _), coded in zip(questions, answers, strict=True)]
        back = back[len(questions) - len(there_and_back) :]
        answers += answer(back)

    out = [COMMENT.format(what="What FlipCrypt makes of a text, and what it makes of that again.", more="")]
    for at, ((method, way, key, text), answer) in enumerate(zip(questions + back, answers, strict=True)):
        out.append(f"\n[{at}]\nmethod: {method}\nway: {way}\n" + (f"key: {quote(key)}\n" if key else ""))
        out.append(f"text: {quote(text)}\nresult: {quote(answer)}\n")
    (folder / "flip_crypt.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    record_qr(apps, folder)
    record_barcodes(apps, folder)
    record_tetris(apps, folder)
    record_caesar(apps, folder)
    record_passwords(apps, folder)
    record_combinations(apps, folder)
    record_keys(apps, folder)
    record_flip_crypt(apps, folder)
