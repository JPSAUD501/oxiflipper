#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The parity ledger: checks it, writes it in its one form, counts it, and looks in Momentum for what it lacks.

    scripts/ledger.py check             what CI runs: needs no copy of Momentum
    scripts/ledger.py format            sorts the lines and writes each in its one form
    scripts/ledger.py table             lines per page, owner, class and state
    scripts/ledger.py missing [folder]  what Momentum's source has and no line covers (scripts/reference.sh first)

docs/product/parity/README.md says what a line holds and what each word means. Its tables of owners and of ports are
read from there, so a name is added in one place.
"""

import ast
import bisect
import collections
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LEDGER = ROOT / "docs/product/parity"
FIELDS = ["id", "what", "values", "source", "class", "owner", "pointer", "state", "evidence", "better"]
REQUIRED = {"id", "what", "source", "class", "owner", "state"}
CLASSES = ["person", "developer", "asset", "workshop", "absent", "inside", "client", "document"]
STATES = ["open", "built", "done", "dropped"]
NEEDS_POINTER = {"developer", "workshop", "absent"}
NEEDS_POINTER_TO_CLOSE = NEEDS_POINTER | {"inside"}
# What evidence can be besides a path in the repository. AGENT is what a closed line for a person cannot lack.
AGENT, DEVICE, OUR_READING, YES = "agent: ", "device: ", "only from our reading", "yes: "
# A place in Momentum, as file:line or file:first-last. What another program does is a permanent link to its source.
PLACE, WEB = re.compile(r"([^:]+):(\d+)(?:-(\d+))?"), "https://"


def dump(row):
    ordered = {key: row[key] for key in FIELDS if key in row}
    ordered.update((key, value) for key, value in row.items() if key not in ordered)
    return json.dumps(ordered, ensure_ascii=False)


def pages():
    return sorted(LEDGER.rglob("*.jsonl"))


def page_name(path):
    return path.relative_to(LEDGER).with_suffix("").as_posix()


def read(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]


def names(heading):
    """The first column of the table under a heading of the README."""
    text = (LEDGER / "README.md").read_text(encoding="utf-8")
    section = re.search(rf"^## {heading}\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    found = re.findall(r"^\| `([^`]+)` \|", section[1], re.M) if section else []
    if not found:
        sys.exit(f"README.md has no table under '{heading}'")
    return set(found)


# --- check


def is_text(value):
    return isinstance(value, str) and value.strip() == value != ""


def is_list(value):
    return isinstance(value, list) and value != []


def is_texts(value):
    return is_list(value) and all(is_text(one) for one in value)


def is_here(evidence):
    """A file of this repository, or a name in it, as path#name."""
    path, _, name = evidence.partition("#")
    file = (ROOT / path).resolve()
    return file.is_relative_to(ROOT) and file.is_file() and name in file.read_text(encoding="utf-8", errors="replace")


def faults(row, page, owners, ports):
    """Everything wrong with one line, as sentences."""
    if unknown := row.keys() - set(FIELDS):
        yield f"unknown field {', '.join(sorted(unknown))}"
    for key in FIELDS:
        value = row.get(key)
        if value is None:
            if key in REQUIRED or key in row:
                yield f"no {key}"
        elif key == "better":
            yield from faults_of_better(value, row)
        elif not {"source": is_texts, "evidence": is_texts, "values": is_list}.get(key, is_text)(value):
            yield f"{key} is empty or of the wrong kind"
    for one in row["source"] if is_texts(row.get("source")) else []:
        if not one.startswith(WEB) and not PLACE.fullmatch(one):
            yield f"source {one} is not a place, as file:line"
    kind, state, owner = row.get("class"), row.get("state"), row.get("owner")
    if kind and kind not in CLASSES:
        yield f"class {kind} does not exist"
    if state and state not in STATES:
        yield f"state {state} does not exist"
    if owner and owner not in owners:
        yield f"owner {owner} is not in the README"
    if kind and (kind == "developer") != page.startswith("platform/"):
        yield "a line for developers lives in platform/, and only there"

    closed = state in ("built", "done")
    pointer = row.get("pointer")
    if not pointer and kind in (NEEDS_POINTER_TO_CLOSE if closed else NEEDS_POINTER):
        yield f"class {kind} needs a pointer"
    if pointer and kind == "developer" and pointer not in ports:
        yield f"port {pointer} is not in the README"

    evidence = row.get("evidence")
    evidence = evidence if is_texts(evidence) else []
    for one in evidence:
        if one != OUR_READING and not one.startswith((AGENT, DEVICE, YES)) and not is_here(one):
            yield f"evidence {one} is not in the repository"
    if state == "dropped" and not any(one.startswith(YES) for one in evidence):
        yield "only the owner's yes drops a line, and it is written in evidence"
    if closed:
        if not any(not one.startswith((AGENT, DEVICE, YES)) for one in evidence):
            yield "closed without evidence"
        if kind == "person" and not any(one.startswith(AGENT) for one in evidence):
            yield "closed without the operation of an agent"
        if state == "done" and not any(one.startswith(DEVICE) for one in evidence):
            yield "done without a device"


def faults_of_better(better, row):
    if not isinstance(better, dict) or not is_text(better.get("weakness")):
        yield "better has no weakness"
        return
    if unknown := better.keys() - {"weakness", "fixed", "same", "accepted"}:
        yield f"unknown field {', '.join(sorted(unknown))} in better"
    if any(not is_text(value) for value in better.values()):
        yield "better has a field that is empty or of the wrong kind"
    if "fixed" in better and "same" in better:
        yield "a weakness is fixed or the same, not both"
    if "same" in better and "accepted" not in better:
        yield "a weakness that stays needs who accepted it"
    if row.get("state") in ("built", "done") and "fixed" not in better and "same" not in better:
        yield "closed with a weakness that is not answered"


def check():
    owners, ports = names("Owners"), names("Ports")
    problems, seen = [], {}
    for path in pages():
        page, last = page_name(path), ""
        text = path.read_text(encoding="utf-8")
        if not text.endswith("\n"):
            problems.append(f"{page}: the last line has no end")
        for number, line in enumerate(text.splitlines(), 1):
            place = f"{page}.jsonl:{number}"
            try:
                row = json.loads(line)
            except ValueError as error:
                problems.append(f"{place}: not JSON: {error}")
                continue
            if not isinstance(row, dict):
                problems.append(f"{place}: not an object")
                continue
            name = str(row.get("id"))
            problems += [f"{place}: {name}: {fault}" for fault in faults(row, page, owners, ports)]
            if name in seen:
                problems.append(f"{place}: {name}: id already used in {seen[name]}")
            elif name <= last:
                problems.append(f"{place}: {name}: out of order, run scripts/ledger.py format")
            elif dump(row) != line:
                problems.append(f"{place}: {name}: not in its one form, run scripts/ledger.py format")
            seen.setdefault(name, place)
            last = max(last, name)
    if not seen:
        problems.append("the ledger is empty")
    print("\n".join(problems) if problems else f"{len(seen)} lines, all sound")
    return bool(problems)


def rewrite():
    for path in pages():
        rows = sorted(read(path), key=lambda row: row["id"])
        path.write_text("".join(dump(row) + "\n" for row in rows), encoding="utf-8")


def table():
    rows = [dict(row, page=page_name(path)) for path in pages() for row in read(path)]
    for key in ("page", "owner"):
        shown = [kind for kind in CLASSES if any(row["class"] == kind for row in rows)]
        states = [state for state in STATES if any(row["state"] == state for row in rows)]
        print("| " + " | ".join([key, "lines", *shown, *states]) + " |")
        print("| --- |" + " ---: |" * (1 + len(shown) + len(states)))
        groups = collections.defaultdict(list)
        for row in rows:
            groups[row[key]].append(row)
        for name, group in [*sorted(groups.items()), ("**all**", rows)]:
            count = collections.Counter(row["class"] for row in group) + collections.Counter(row["state"] for row in group)
            print("| " + " | ".join(map(str, [name, len(group), *(count[one] or "" for one in shown + states)])) + " |")
        print()


# --- missing: a route of its own through the source, which knows nothing of how the ledger was written

Item = collections.namedtuple("Item", "kind name path first last")
STRING = r'"((?:[^"\\]|\\.)*)"'
NOT_READ = ("applications/debug/unit_tests/", "applications/examples/", "applications/external/", "lib/u8g2/")


def words(text):
    text = re.sub(r"([a-z0-9])([A-Z])", r"\1 \2", str(text))
    return " " + " ".join(re.findall(r"[a-z0-9]+", text.lower())) + " "


def without_comments(text):
    """Comments become spaces, so that every place stays where it was."""

    def blank(match):
        return match[0] if match[0][0] in "\"'" else re.sub(r"[^\n]", " ", match[0])

    return re.sub(r"\"(?:[^\"\\\n]|\\.)*\"|'(?:[^'\\\n]|\\.)*'|//[^\n]*|/\*.*?\*/", blank, text, flags=re.S)


class Source:
    def __init__(self, folder):
        self.folder = folder
        self.files = {}
        self.constants = collections.defaultdict(dict)
        for top in ("applications", "lib", "targets"):
            for path in sorted((folder / top).rglob("*.[ch]")):
                name = path.relative_to(folder).as_posix()
                if name.startswith(NOT_READ):
                    continue
                self.files[name] = text = without_comments(path.read_text(encoding="utf-8", errors="replace"))
                for found in re.finditer(rf"#define\s+(\w+)\s+\(?{STRING}|\b(\w+)(?:\[\])?\s*=\s*{STRING}\s*;", text):
                    self.constants[found[1] or found[3]][name] = found[2] or found[4]

    def line(self, name, offset, starts={}):
        if name not in starts:
            starts[name] = [found.start() for found in re.finditer(r"^", self.files[name], re.M)]
        return bisect.bisect_right(starts[name], offset)

    def item(self, kind, name, path, first, last):
        return Item(kind, name, path, self.line(path, first), self.line(path, last))

    def text(self, argument, path):
        """The words that an argument stands for, or none when only the running program knows."""
        parts = re.findall(rf"{STRING}|(\w+)", argument)
        if parts and not re.sub(rf"{STRING}|\s", "", argument):
            return "".join(part for part, _ in parts)
        found = self.constants.get(argument.strip(), {})
        return found.get(path) or (next(iter(found.values())) if len(set(found.values())) == 1 else None)

    def calls(self, pattern, where=""):
        """Each call of a function whose name fits: its file, name, arguments, start and end."""
        for path, text in self.files.items():
            if not path.startswith(where):
                continue
            for found in re.finditer(rf"\b({pattern})\s*\(", text):
                if re.search(r"(#define\s+|\w[\s*]+)$", text[max(0, found.start() - 40) : found.start()].rpartition("\n")[2]):
                    continue  # its own declaration
                depth, start, arguments = 1, found.end(), []
                for token in re.finditer(rf"{STRING}|[(){{}},]", text[found.end() :]):
                    place = found.end() + token.start()
                    if token[0] in "({":
                        depth += 1
                    elif token[0] in ")}":
                        depth -= 1
                    if depth == 0 or depth == 1 and token[0] == ",":
                        arguments.append(text[start:place].strip())
                        start = place + 1
                    if depth == 0:
                        yield path, found[1], arguments, found.start(), place
                        break

    def block(self, path, opening):
        """What is between the braces after a text that opens a table, and where it starts."""
        text = self.files[path]
        found = re.search(opening + r"[^{;]*\{", text)
        if not found:
            sys.exit(f"{path} has no {opening}: the way to read it has to be written again")
        depth = 1
        for token in re.finditer(rf"{STRING}|[{{}}]", text[found.end() :]):
            depth += {"{": 1, "}": -1}.get(token[0], 0)
            if depth == 0:
                return text[found.end() : found.end() + token.start()], found.end()

    def entries(self, kind, path, opening, pattern):
        body, start = self.block(path, opening)
        for found in re.finditer(pattern, body):
            yield self.item(kind, found[1], path, start + found.start(), start + found.end())


def scenes(source):
    for path, _, arguments, first, last in source.calls("ADD_SCENE"):
        yield source.item("scene", arguments[1], path, first, last)


def menus(source):
    calls = r"submenu_add_item(?:_ex)?|submenu_add_lockable_item|variable_item_list_add|button_menu_add_item"
    for path, name, arguments, first, last in source.calls(calls):
        if not path.startswith(("applications/services/gui/modules/", "applications/system/js_app/")):
            yield source.item("menu item", source.text(arguments[1], path), path, first, last)


def protocols(source):
    for path in source.files:
        if re.match(r"lib/infrared/encoder_decoder/.*/infrared_protocol_\w+\.c$", path):
            for found in re.finditer(rf"\.name = {STRING}", source.files[path]):
                yield source.item("infrared protocol", found[1], path, *found.span())
        if re.match(r"lib/ibutton/protocols/(dallas|misc)/protocol_\w+\.c$", path):
            for found in re.finditer(r"\.name = ([^,]+),", source.files[path]):
                yield source.item("iButton protocol", source.text(found[1], path), path, *found.span())
    rfid = "lib/lfrfid/protocols/lfrfid_protocols.c"
    yield from source.entries("RFID protocol", rfid, r"lfrfid_protocols\[\]", r"&protocol_(\w+)")
    yield from source.entries("NFC protocol", "lib/nfc/protocols/nfc_device_defs.c", r"nfc_devices\[", r"&nfc_device_(\w+)")
    # The ones turned off are there too, behind a comment, and the ledger says what became of them.
    registry = "lib/subghz/protocols/protocol_items.c"
    for number, line in enumerate((source.folder / registry).read_text(encoding="utf-8").splitlines(), 1):
        if found := re.search(r"&subghz_protocol_(\w+),", line):
            yield Item("Sub-GHz protocol", found[1], registry, number, number)


def commands(source):
    for path, name, arguments, first, last in source.calls(r"cli_registry_add_command(?:_ex)?|CLI_COMMAND_INTERFACE"):
        name = arguments[0] if name == "CLI_COMMAND_INTERFACE" else source.text(arguments[1], path)
        if not path.startswith("lib/toolbox/cli/"):
            yield source.item("command", name, path, first, last)
    for path, text in source.files.items():
        if "cli" not in path.rpartition("/")[2] and "/cli/" not in path:
            continue
        for found in re.finditer(rf"furi_string_\w*(?:cmp|equal)\w*\(\s*\w+,\s*{STRING}", text):
            if words(found[1]).strip():
                yield source.item("word of a command", found[1], path, *found.span())
        if path.startswith("applications/main/nfc/cli/commands/"):
            for found in re.finditer(rf"\.(?:name|long_name) = {STRING}", text):
                yield source.item("word of a command", found[1], path, *found.span())
    yield from source.entries("word of a command", "applications/services/storage/storage_cli.c", r"storage_cli_commands\[\]", rf"\{{\s*{STRING}")


def messages(source):
    folder = source.folder / "assets/protobuf"
    if not list(folder.glob("*.proto")):
        sys.exit(f"{folder} is empty: run scripts/reference.sh")
    for path in sorted(folder.glob("*.proto")):
        name = path.relative_to(source.folder).as_posix()
        text = without_comments(path.read_text(encoding="utf-8"))
        for number, line in enumerate(text.splitlines(), 1):
            if found := re.match(r"\s*message (\w+)|\s*(\w+) = \d+;|\s*(?:repeated )?[\w.]+ (\w+) = \d+", line):
                kind = "message" if found[1] else "value of a message" if found[2] else "field of a message"
                yield Item(kind, found[1] or found[2] or found[3], name, number, number)


def scripts_that_type(source):
    helpers = "applications/main/bad_usb/helpers/"
    pair = rf"\{{{STRING},"
    yield from source.entries("BadUSB command", helpers + "ducky_script_commands.c", r"ducky_commands\[\]", pair)
    for table in ("modifier_keys", "keys", "media_keys", "mouse_keys"):
        yield from source.entries("BadUSB key", helpers + "ducky_script_keycodes.c", rf"ducky_{table}\[\]", pair)


def script_modules(source):
    folder = "applications/system/js_app/"
    for path, app in apps(source, folder):
        if app["appid"].startswith("js_"):
            yield Item("script module", app["appid"].removeprefix("js_"), path, app["line"], app["line"])
    for path, text in source.files.items():
        if not path.startswith(folder):
            continue
        field = rf"JS_FIELD\(\s*{STRING}|mjs_set\([^;]*?{STRING}, ~0"
        if "/js_gui/" in path:
            field += rf"|\.name = {STRING}"
        for found in re.finditer(field, text):
            yield source.item("script function", next(filter(None, found.groups())), path, *found.span())


def notifications(source):
    folder = "applications/services/notification/notification_messages"
    for path in (folder + ".h", folder + "_notes.h"):
        for found in re.finditer(r"extern const Notification(?:Message|Sequence) (?:message|sequence)_(\w+);", source.files[path]):
            yield source.item("notification", found[1], path, *found.span())


def file_keys(source):
    values = r"(?:string|hex|bool|float|u?int32|header)\w*"
    for path, name, arguments, first, last in source.calls(rf"flipper_format_(?:read|write|update|insert_or_update)_{values}"):
        if path.startswith(("lib/flipper_format/", "applications/services/rpc/")) or len(arguments) < 2:
            continue
        key = source.text(arguments[1], path)
        if key and "comment" not in name:
            yield source.item("type of a file" if "write_header" in name else "key of a file", key, path, first, last)
    settings = "lib/momentum/settings.c"
    yield from source.entries("key of a file", settings, r"momentum_settings_entries\[\]", r"setting_\w+\((\w+)")


def apps(source, where):
    """The apps that the .fam files under a folder describe. They are Python, and they are read, never run."""
    for path in sorted((source.folder / where).rglob("application.fam")):
        for call in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
            if isinstance(call, ast.Call) and getattr(call.func, "id", "") == "App":
                app = {one.arg: one.value.value for one in call.keywords if isinstance(one.value, ast.Constant)}
                kind = next((one.value.attr for one in call.keywords if one.arg == "apptype"), "")
                yield path.relative_to(source.folder).as_posix(), dict(app, line=call.lineno, kind=kind)


def every_app(source):
    for path, app in apps(source, "applications"):
        folder = path.rpartition("/")[0]
        if path.startswith(NOT_READ[:2]) or app["kind"] in ("METAPACKAGE", "STARTUP") or "/js_app/" in path:
            continue
        yield Item("app", app.get("name") or app["appid"], folder + "/", app["line"], app["line"])


EXTRACT = [scenes, menus, protocols, commands, messages, scripts_that_type, script_modules, notifications, file_keys, every_app]


def owner_folder(path):
    """Where a thing with a short name may be named by a line that points at the file next to it."""
    parts = path.split("/")
    depth = 3 if parts[0] == "applications" else 2
    return "/".join(parts[:depth])


def missing(folder):
    if not (folder / "applications").is_dir():
        sys.exit(f"{folder} has no copy of Momentum: run scripts/reference.sh")
    places, texts = collections.defaultdict(list), collections.defaultdict(list)
    for row in (row for path in pages() for row in read(path)):
        text = words(" ".join([row["id"].partition(".")[2], row["what"], *map(str, row.get("values", []))]))
        for place in row["source"]:
            if place.startswith(WEB):
                continue
            path, first, last = PLACE.fullmatch(place).groups()
            places[path].append((int(first), int(last or first)))
            for near in {path, owner_folder(path)}:
                texts[near].append(text)
    joined = {near: "|".join(set(found)) for near, found in texts.items()}
    everything = "|".join(joined.values())
    cited = "\n".join(places)

    def covered(item):
        if item.kind == "app":
            return item.path in cited
        if item.kind == "scene" and re.search(rf"^{re.escape(owner_folder(item.path))}/.*scene_{item.name}\.c$", cited, re.M):
            return True
        if any(first <= item.last and item.first <= last for first, last in places.get(item.path, [])):
            return True
        if item.name is None:
            return item.path in places
        if item.kind.endswith("of a file"):  # a format is told once, and many places read it
            return words(item.name) in everything
        return any(words(item.name) in joined.get(near, "") for near in (item.path, owner_folder(item.path)))

    source = Source(folder)
    print("| what | found | without a line |\n| --- | ---: | ---: |")
    holes = []
    for extract in EXTRACT:
        items = sorted(set(extract(source)), key=lambda item: (item.kind, item.path, item.first))
        for kind in dict.fromkeys(item.kind for item in items):
            group = [item for item in items if item.kind == kind]
            open_ones = [item for item in group if not covered(item)]
            print(f"| {kind} | {len(group)} | {len(open_ones)} |")
            holes += open_ones
    print()
    for item in holes:
        print(f"{item.path}:{item.first}: {item.kind}: {item.name}")
    return bool(holes)


def main(arguments):
    match arguments:
        case ["check"]:
            return check()
        case ["format"]:
            return rewrite()
        case ["table"]:
            return table()
        case ["missing"]:
            return missing(ROOT / ".reference/momentum")
        case ["missing", folder]:
            return missing(pathlib.Path(folder))
    return __doc__


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
