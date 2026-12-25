#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/flipbip.golden, which our FlipBIP is compared with.

    python3 -m venv venv && venv/bin/pip install bip-utils==2.14.1
    venv/bin/python tools/codes/flipbip.py MOMENTUM_APPS VECTORS BIP32 crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. VECTORS is vectors.json of github.com/trezor/python-mnemonic at b57a5ad77a981e743f4167ab2f7927a55c1e82a8, which
BIP39 names as its test vectors. BIP32 is bip-0032.mediawiki of github.com/bitcoin/bips, whose test vectors are in it.

Every answer is that of the source of Momentum's app, compiled here by flipbip.c. The published vectors have to say the
same, and so does bip-utils, which nobody here nor there wrote. It stops when one of them does not. Three things are
only from bip-utils:

- The case of the letters in an Ethereum address, from EIP-55. Momentum's app writes all of them small.
- The public keys of the account and of its branch. Momentum's app writes 33 zeros in the place of the key itself,
  because it never works it out there. All that is before the key in them is the same.
- The seeds of passphrases with accents, which BIP39 wants taken apart (NFKD). The keyboard of Momentum has none.
"""

import hmac
import json
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from bip_utils import Base58Decoder, Bip32Slip10Secp256k1, Bip39SeedGenerator, Bip44, Bip44Changes, Bip44Coins

COMMENT = """# Wallets of FlipBIP. tools/codes/flipbip.c says what is in the fields.
# Made by tools/codes/flipbip.py, from Momentum-Apps 85b0cdb. BIP39, BIP32 and bip-utils 2.14.1 say the same.
"""
COINS = [Bip44Coins.BITCOIN, Bip44Coins.ETHEREUM, Bip44Coins.DOGECOIN, Bip44Coins.ZCASH]
NAMES = ["BTC", "ETH", "DOGE", "ZEC"]
KNOWN = "abandon " * 11 + "about"
HARD = 0x8000_0000

STORAGE = """
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef void Storage;
typedef struct File {
    char path[64];
    bool is_there;
    uint8_t bytes[2048];
    size_t size, at;
    struct File* there;
} File;
typedef int FS_Error;
typedef struct { int size; } FileInfo;
enum { FSE_OK, FSE_NOT_EXIST };
enum { FSAM_READ, FSAM_WRITE, FSOM_OPEN_EXISTING, FSOM_OPEN_ALWAYS, FSOM_OPEN_APPEND };
#define EXT_PATH(path) "/ext/" path
#define furi_record_open(record) 0
#define furi_record_close(record)
File* storage_file_alloc(Storage*);
void storage_file_free(File*);
bool storage_file_open(File*, const char*, int, int);
bool storage_file_close(File*);
size_t storage_file_read(File*, void*, size_t);
size_t storage_file_write(File*, const void*, size_t);
bool storage_file_eof(File*);
bool storage_file_exists(Storage*, const char*);
int storage_common_stat(Storage*, const char*, FileInfo*);
bool storage_simply_remove(Storage*, const char*);
bool storage_simply_mkdir(Storage*, const char*);
"""
LOADER = "#include <ctype.h>\n#include <stdlib.h>\n#include <string.h>\n"
RANDOM = "#include <stdint.h>\nvoid furi_hal_random_fill_buf(uint8_t*, uint32_t);\nuint32_t furi_hal_random_get(void);\n"


def cut(text, start, end):
    """From the line that starts with this to the first one that is that."""
    at = text.index(f"\n{start}") + 1
    return text[at : text.index(f"\n{end}", at) + len(end) + 1] + "\n"


def build(app, place):
    scene = (app / "views/flipbip_scene_1.c").read_text()
    rules = [
        "#define TEXT_BUFFER_SIZE 256\n",
        cut((app / "flipbip.h").read_text(), "typedef enum {\n    FlipBipStatusSuccess", "} FlipBipStatus;"),
        "typedef struct View View;\ntypedef void* FlipBipScene1Callback;\n",
        "".join(re.findall(r"#define (?:DERIV|MAX|NUM|PAGE|TEXT_QR)\w+ .*\n", scene)),
        cut(scene, "typedef struct {\n    int page;", "} FlipBipScene1Model;"),
        "static HDNode* s_addr_node;\n",
        cut(scene, "static void flipbip_scene_1_init_address(", "}"),
        cut(scene, "static int flipbip_scene_1_model_init(", "}"),
    ]
    for name, text in [
        ("storage/storage.h", STORAGE),
        ("loader/loader.h", LOADER),
        ("furi_hal_random.h", RANDOM),
        ("wallet_rules.c", "".join(rules)),
    ]:
        (place / name).parent.mkdir(exist_ok=True)
        (place / name).write_text(text)
    crypto = app / "lib/crypto"
    names = "address base58 bignum bip32 bip39 bip39_english blake256 blake2b curves ecdsa groestl hasher hmac hmac_drbg"
    names += " memzero nist256p1 pbkdf2 rand rc4 rfc6979 ripemd160 secp256k1 sha2 sha3"
    sources = [crypto / f"{name}.c" for name in names.split()]
    sources += [app / "helpers/flipbip_file.c", app / "helpers/flipbip_string.c", app / "flipbip_coins.c"]
    program = place / "program"
    here = Path(__file__).with_name("flipbip.c")
    folders = [f"-I{folder}" for folder in (place, app, crypto)]
    # Without what nothing calls, which would want the curves that no coin here has.
    options = ["-std=gnu11", "-O1", "-w", "-ffunction-sections", "-Wl,--gc-sections"]
    subprocess.run(["gcc", *options, *folders, here, *sources, "-o", program], check=True)
    return program


def ask(program, *questions):
    """The fields of each answer, in their order."""
    text = "".join(f"{question}\n" for question in questions).encode()
    answers = subprocess.run([program], input=text, capture_output=True, check=True).stdout.decode()
    answers = [[line.split(": ", 1) for line in answer.splitlines()] for answer in answers.split("\n\n")[:-1]]
    assert len(answers) == len(questions)
    return answers


def fields(pairs):
    return "".join(f"{key}: {value}\n" for key, value in pairs)


def hexed(text):
    return text.encode().hex() or "-"


def check_wallet(coin, passphrase, phrase, answer):
    """The answer with what only bip-utils says in it."""
    given = dict(answer)
    seed = Bip39SeedGenerator(phrase).Generate(passphrase)
    root = Bip44.FromSeed(seed, COINS[coin])
    account = root.Purpose().Coin().Account(0)
    branch = account.Change(Bip44Changes.CHAIN_EXT)
    addresses = [branch.AddressIndex(at).PublicKey().ToAddress() for at in range(6)]
    assert given["seed"] == seed.hex()
    assert given["root private"] == root.PrivateKey().ToExtended()
    for name, node in [("account", account), ("branch", branch)]:
        assert given[f"{name} private"] == node.PrivateKey().ToExtended()
        public = node.PublicKey().ToExtended()
        whole = Base58Decoder.CheckDecode(public)
        assert Base58Decoder.CheckDecode(given[f"{name} public"]) == whole[:45] + bytes(33)
        given[f"{name} public"] = public
    theirs = [value for key, value in answer if key == "address"]
    assert theirs == [address.lower() if coin == 1 else address for address in addresses]
    known = [(key, given[key] if key.endswith("public") else value) for key, value in answer]
    return known + [("shown", address) for address in addresses]


def record_wallets(program, vectors):
    chance = random.Random(2026)
    asked = []
    for at, (entropy, phrase, seed, root) in enumerate(vectors):
        asked.append((at % 4, "TREZOR", phrase, seed, root))
    asked += [(coin, "", KNOWN, None, None) for coin in range(4)]
    passphrases = ["a", "with spaces  and   more", "x" * 100, "Senha 123"]
    # From one block of the hash on, and as long as the app takes.
    passphrases += ["y" * 111, "z" * 112, "w" * 255, "~!@#$%^&*()"]
    for at, passphrase in enumerate(passphrases):
        entropy = chance.randbytes([16, 24, 32][at % 3])
        [[(_, phrase)]] = ask(program, f"words {entropy.hex()}")
        asked.append((at % 4, passphrase, phrase, None, None))
    answers = ask(program, *(f"wallet {coin} {hexed(text)} {phrase}" for coin, text, phrase, _, _ in asked))
    out = []
    for at, ((coin, passphrase, phrase, seed, root), answer) in enumerate(zip(asked, answers, strict=True)):
        given = dict(answer)
        if seed:
            # The vectors were made for the versions of Bitcoin.
            assert given["seed"] == seed and (coin == 2 or given["root private"] == root)
        answer = check_wallet(coin, passphrase, phrase, answer)
        head = [("coin", NAMES[coin]), ("phrase", phrase), ("passphrase", f'"{passphrase}"')]
        out.append(f"\n[wallet {at}]\n{fields(head)}{fields(answer)}")
    return out


def record_phrases(program, vectors):
    out = []
    answers = ask(program, *(f"words {entropy}" for entropy, *_ in vectors))
    for at, ((entropy, phrase, *_), [(_, theirs)]) in enumerate(zip(vectors, answers, strict=True)):
        assert theirs == phrase
        out.append(f"\n[words {at}]\nentropy: {entropy}\nphrase: {phrase}\n")
    # What the app takes from a keyboard, and what it does not.
    long = vectors[-1][1]
    [[(_, fifteen)], [(_, twenty_one)]] = ask(program, f"words {'11' * 20}", f"words {'22' * 28}")
    phrases = [KNOWN, KNOWN.replace("about", "abandon"), KNOWN.replace("about", "abou")]
    phrases += [KNOWN.replace("about", "aboutt")]
    phrases += [KNOWN.upper(), KNOWN.capitalize(), KNOWN + " ", " " + KNOWN, KNOWN.replace(" ", "  ", 1)]
    phrases += [KNOWN[: KNOWN.rindex(" ")], fifteen, twenty_one, long + " " + long, "zoo", " ".join(["zoo"] * 24)]
    answers = ask(program, *(f"check {hexed(phrase)}" for phrase in phrases))
    for at, (phrase, answer) in enumerate(zip(phrases, answers, strict=True)):
        out.append(f'\n[check {at}]\ntext: "{phrase}"\n{fields(answer)}')
    return out


def record_accents():
    out = []
    letters = "àèìòùÀÈÌÒÙáéíóúÁÉÍÓÚâêîôûÂÊÎÔÛãõñÃÕÑäëïöüÄËÏÖÜçÇ"
    for at, passphrase in enumerate(["Coração", "coração de leão às 5", *letters]):
        quoted = "".join(chr(byte) if byte < 0x80 else f"\\x{byte:02X}" for byte in passphrase.encode())
        seed = Bip39SeedGenerator(KNOWN).Generate(passphrase).hex()
        out.append(f'\n[accents {at}]\nphrase: {KNOWN}\npassphrase: "{quoted}"\nseed: {seed}\n')
    return out


def our_key(phrase):
    """See `Vault::of` in apps/flipbip/src/vault.rs."""
    return "".join(hmac.digest(phrase.encode(), b"FlipBIP file key" + bytes([half]), "sha512").hex() for half in (1, 2))


def record_files(program, vectors):
    chance = random.Random(2027)
    out = []
    phrases = [KNOWN, vectors[-1][1], vectors[13][1]]
    theirs = [("files", chance.randbytes(128).hex(), phrase) for phrase in phrases]
    # The same with the key that ours would have, which comes from the phrase, for what it writes.
    ours = [("our files", our_key(phrase), phrase) for phrase in phrases]
    answers = ask(program, *(f"save {key} {phrase}" for _, key, phrase in theirs + ours))
    for at, ((name, _, phrase), answer) in enumerate(zip(theirs + ours, answers, strict=True)):
        out.append(f"\n[{name} {at}]\n{fields(answer)}phrase: {phrase}\n")

    # What the app makes of files that something else wrote or that lost something.
    key, data = (value[1:-1].replace("\\x0A", "\n") for _, value in answers[0])
    pairs = [
        ("capitals", "fb01" + key[4:].upper(), "fb01" + data[4:].upper()),
        ("no last line", key.strip(), data.strip()),
        ("more lines", key + "more\n", data + "more\n"),
        ("another mark", key, "fb02" + data[4:]),
        ("another key", "fb01" + key[5:-1] + "0\n", data),
        ("half of the data", key, data[:200] + "\n"),
        ("a little of the data", key, data[:60] + "\n"),
        ("nothing", key, ""),
    ]
    answers = ask(program, *(f"load {hexed(key)} {hexed(data)}" for _, key, data in pairs))
    for (name, key, data), answer in zip(pairs, answers, strict=True):
        quoted = [(field, '"' + text.replace("\n", "\\x0A") + '"') for field, text in [("key", key), ("data", data)]]
        out.append(f"\n[files with {name}]\n{fields(quoted)}{fields(answer)}")
    return out


def record_paths(program, text):
    """The test vectors in the text of BIP32."""
    asked = []
    for vector in re.split(r"===Test vector \d+===", text)[1:]:
        seed = re.search(r"Seed \(hex\): ([0-9a-f]+)", vector)
        if not seed:
            break
        chains = re.findall(r"\* Chain (m\S*)\n\*\* ext pub: (\w+)\n\*\* ext prv: (\w+)", vector)
        for path, public, private in chains:
            steps = path.replace("<sub>H</sub>", "'").split("/")[1:]
            indexes = [int(step.rstrip("'")) + (HARD if step.endswith("'") else 0) for step in steps]
            asked.append((seed[1], indexes, private, public))
    assert len(asked) == 17
    out = []
    answers = ask(program, *(f"path {seed} {' '.join(map(str, indexes))}" for seed, indexes, *_ in asked))
    for at, ((seed, indexes, private, public), answer) in enumerate(zip(asked, answers, strict=True)):
        node = Bip32Slip10Secp256k1.FromSeed(bytes.fromhex(seed))
        for index in indexes:
            node = node.ChildKey(index)
        assert dict(answer) == {"private": private, "public": public}
        assert (node.PrivateKey().ToExtended(), node.PublicKey().ToExtended()) == (private, public)
        path = " ".join(map(str, indexes))
        out.append(f"\n[path {at}]\nseed: {seed}\nindexes: {path or '-'}\n{fields(answer)}")
    return out


if __name__ == "__main__":
    apps, vectors, bip32, folder = map(Path, sys.argv[1:])
    vectors = json.loads(vectors.read_text())["english"]
    with tempfile.TemporaryDirectory() as place:
        program = build(apps / "flipbip", Path(place))
        out = [COMMENT, *record_wallets(program, vectors), *record_phrases(program, vectors)]
        out += [*record_accents(), *record_files(program, vectors), *record_paths(program, bip32.read_text())]
    (folder / "flipbip.golden").write_text("".join(out))
