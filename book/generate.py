"""Writes the generated parts of the book into src/, then the book is built by mdbook.

    python book/generate.py [--calmsynth <exe>] [--factory <CalmSynth-Factory>]

* src/modules/: a page for each kind of module by what it does, from `calmsynth kinds --json`, so
  what the book says of a module is what the player hears on Alt+Space.
* src/tutorials/: the factory's tutorials, a page each, their `calmsynth` blocks turned into
  buttons that copy commands which run as they are against a live instance.
* src/statistics.md: counts of everything, from the engine, the factory and the repository.
* src/SUMMARY.md: SUMMARY.in.md with the generated pages put in.

Everything it writes is gitignored; the hand-written chapters are the rest of src/.
"""

import argparse
import collections
import html
import json
import os
import re
import shutil
import subprocess
import sys
from datetime import date

BOOK = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(BOOK)
SRC = os.path.join(BOOK, "src")

# A page for each of what kinds do, a kind's first tag, as calmsynth_engine::kinds::FUNCTIONS; and
# the Airwindows effects on pages of their own, so as not to bury the rest of filters and effects.
CATEGORIES = [
    ("oscillators", "Oscillators"),
    ("kits", "Kits"),
    ("physical", "Physical"),
    ("additive", "Additive"),
    ("filters", "Filters"),
    ("distortion", "Distortion"),
    ("effects", "Effects"),
    ("mixing", "Mixing"),
    ("modulators", "Modulators"),
    ("gates", "Gates"),
    ("transforms", "Transforms"),
    ("DSP code", "DSP code"),
    ("notes", "Notes"),
    ("flows", "Flows"),
    ("metamodules", "Metamodules"),
    ("airwindows", "Airwindows"),
    ("airwindows ports", "Airwindows ports"),
    ("debugging", "Debugging"),
    ("Rory's specials", "Rory's Specials"),
]

# The tutorial folders, in the order of the factory library chapter.
TUTORIALS = [
    ("bass", "Bass"),
    ("drum", "Drum"),
    ("fx", "FX"),
    ("key", "Key"),
    ("lead", "Lead"),
    ("pad", "Pad"),
    ("pluck", "Pluck"),
    ("physical", "Physical"),
    ("modern 808s", "Modern 808s"),
    ("dubstep essentials", "Dubstep essentials"),
]

# A section within a page, where its title is not its name with a capital: a page whose kinds are
# in sections ("lo-fi" of Airwindows', "Surge XT" of the filters) has a section for each.
BRANCH_TITLES = {"lo-fi": "Lo-Fi"}

# A kind whose own title says too little where its shortcuts are listed under it.
KIND_HEADINGS = {"logic gate": "Logic gates"}

# Commands a tutorial runs for the reader that change nothing; the copied commands leave them
# out.
READ_ONLY = {"render", "analyze", "compare", "partials", "movement", "differ", "sweep", "show", "describe"}


def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as file:
        file.write(text)


def number(value):
    """A number as a person writes it: a float32's noise rounded off, no trailing zeros."""
    if isinstance(value, float):
        value = float(f"{value:.6g}")
        if value.is_integer():
            value = int(value)
    return str(value)


def spoken_list(words, last="or"):
    words = list(words)
    if len(words) < 3:
        return f" {last} ".join(words)
    return ", ".join(words[:-1]) + f" {last} " + words[-1]


def key_name(midi):
    names = ["C", "C sharp", "D", "D sharp", "E", "F", "F sharp", "G", "G sharp", "A", "A sharp", "B"]
    return f"{names[midi % 12]} {midi // 12 - 1}"


# ---------------------------------------------------------------------------------------------
# Modules

def kinds(calmsynth):
    out = subprocess.run([calmsynth, "kinds", "--json"], capture_output=True, check=True)
    return json.loads(out.stdout.decode("utf-8"))


def grouped(entries):
    """The catalogue's entries as kinds: a kind with shortcuts is one group, its shortcuts in
    order, where the catalogue lists them together."""
    groups = collections.OrderedDict()
    for entry in entries:
        groups.setdefault(entry["shortcut_of"] or entry["key"], []).append(entry)
    return list(groups.values())


def merged_parts(group, which):
    """Each part any entry of the group has, by name, in the order first met, with whether its
    starting value is the same in every entry."""
    parts = collections.OrderedDict()
    for entry in group:
        for part in entry[which]:
            if part["name"] not in parts:
                parts[part["name"]] = dict(part, varies=False)
            elif part.get("value") != parts[part["name"]].get("value"):
                parts[part["name"]]["varies"] = True
    return list(parts.values())


def described(text, indent="  "):
    """A description as the controller's box has it, a line each, made Markdown paragraphs: within
    a list item, each line after the first is a paragraph of the item, indented under it."""
    first, *rest = [line for line in text.split("\n") if line.strip()] or [""]
    return first + "".join(f"\n\n{indent}{line}" for line in rest)


def input_line(part):
    if part["audio"]:
        what = "sound, stereo" if part["stereo"] else "sound"
    else:
        unit = f" {part['unit']}" if part["unit"] else ""
        what = f"rests at {number(part['rest'])}{unit}"
    return f"* **{part['name']}** ({what}). {described(part['description'])}"


def output_line(part):
    if part["audio"]:
        what = "sound, stereo" if part["stereo"] else "sound"
    else:
        what = f"usually {number(part['lowest'])} to {number(part['highest'])}"
    return f"* **{part['name']}** ({what}). {described(part['description'])}"


def setting_line(part):
    value = part["value"]
    kind = value["kind"]
    if kind == "number":
        unit = f" {value['unit']}" if value["unit"] else ""
        what = f"a number, starts at {number(value['value'])}{unit}"
    elif kind == "whole":
        what = f"{value['least']} to {value['most']}, starts at {value['value']}"
    elif kind == "choice":
        options = value["options"]
        what = spoken_list(options) if len(options) <= 8 else f"{len(options)} choices"
        if not part["varies"]:
            what += f"; starts at {options[value['chosen']]}"
    elif kind == "switch":
        what = "on or off" if part["varies"] else f"on or off; starts {'on' if value['on'] else 'off'}"
    elif kind == "key":
        what = f"a key, starts at {key_name(value['value'])}"
    elif kind == "formula":
        what = f"a formula, starts as {value['text']}" if value["text"] else "a formula"
    else:
        what = {"table": "a wavetable", "sample": "a sample file", "text": "words"}.get(kind, kind)
    line = f"* **{part['name']}** ({what}). {described(part['description'])}"
    if kind == "choice" and len(value["options"]) > 8:
        line += "\n\n  The choices: " + spoken_list(value["options"]) + "."
    return line


def module_section(group, depth=2):
    """A kind's section, its heading `depth` deep: 2 in a chapter, 3 in a branch's section."""
    first = group[0]
    title = KIND_HEADINGS.get(first["kind_title"], first["kind_title"])
    lines = [f"{'#' * depth} {title[0].upper() + title[1:]}", ""]
    if first["shortcut_of"]:
        lines += [f"Inserted as {spoken_list([e['key'] for e in group])}.", ""]
    else:
        lines += [f"Inserted as {first['key']}.", ""]
    lines += [described(first["about"], indent=""), ""]
    # The minimixer's inputs are the same on every module that has one, and are described once,
    # in the chapter's introduction; each module says only which of them it has.
    mixer = [p for p in merged_parts(group, "inputs") if p.get("category") == "minimixer"]
    if mixer:
        names = [p["name"].removeprefix("minimixer ") for p in mixer]
        if len(names) == 11:
            lines += ["It has the whole minimixer (section 12.1).", ""]
        else:
            listed = ", ".join(names[:-1]) + " and " + names[-1] if len(names) > 1 else names[0]
            lines += [f"It has these parts of the minimixer (section 12.1): {listed}.", ""]
    for which, heading, line in (
        ("inputs", "Inputs", input_line),
        ("outputs", "Outputs", output_line),
        ("settings", "Settings", setting_line),
    ):
        parts = [p for p in merged_parts(group, which) if p.get("category") != "minimixer"]
        if parts:
            lines += [f"{'#' * (depth + 1)} {title[0].upper() + title[1:]}: {heading.lower()}", ""]
            lines += [line(part) for part in parts]
            lines.append("")
    return "\n".join(lines)


ORIGINS = ["CalmSynth", "Surge XT", "Serum", "Airwindows"]


def page_of(entry):
    """The page a kind is on: what it does, its first tag, or for an Airwindows effect, the page of
    Chris's own or of the ports."""
    if "Airwindows" in entry["tags"]:
        return "airwindows ports" if "port" in entry["tags"] else "airwindows"
    return entry["tags"][0]


def branch_of(group):
    """The section of its page a kind is in: where it came from, "Surge XT", where that is not
    CalmSynth itself; for an Airwindows effect, its category, "ambience", the last of its tags
    before "Airwindows" (its first, "filters", stands for Airwindows' own "filter")."""
    tags = group[0]["tags"]
    if "Airwindows" in tags:
        before = tags[: tags.index("Airwindows")]
        return before[-1] if len(before) > 1 else {"filters": "filter"}.get(before[0], before[0])
    origin = next((tag for tag in tags if tag in ORIGINS), "CalmSynth")
    return "" if origin == "CalmSynth" else origin


def module_pages(entries):
    pages = []
    for key, title in CATEGORIES:
        mine = [e for e in entries if page_of(e) == key]
        if not mine:
            continue
        groups = grouped(mine)
        body = [f"# {title}", ""]
        body.append(
            f"{len(groups)} {'module' if len(groups) == 1 else 'modules'}, "
            f"inserted under {len(mine)} {'name' if len(mine) == 1 else 'names'}."
        )
        body.append("")
        branches = collections.OrderedDict()
        for group in groups:
            branches.setdefault(branch_of(group), []).append(group)
        if list(branches) == [""]:
            body += [module_section(group) for group in groups]
        else:
            # A section for each, alphabetical; CalmSynth's own kinds first, outside them.
            for branch, its in sorted(branches.items(), key=lambda item: (item[0] != "", item[0].lower())):
                if branch:
                    body += [f"## {BRANCH_TITLES.get(branch, branch[0].upper() + branch[1:])}", ""]
                body += [module_section(group, 3 if branch else 2) for group in its]
        path = f"modules/{slug(title)}.md"
        write(os.path.join(SRC, path), "\n".join(body))
        pages.append((title, path))
    return pages


# ---------------------------------------------------------------------------------------------
# Tutorials

def file_name(path):
    """`patches/bass/Acid Bass CL.calmsynth` as the reader keeps it: in the folder they run the
    commands from."""
    return path.replace("\\", "/").rsplit("/", 1)[-1]


def runnable(lines, title):
    """A tutorial block's commands as PowerShell that runs against the one live instance: `new`
    makes the patch file and loads it, `load` and `save` are commands of their own, the edits
    between them one batch each, and shipped paths are the reader's own files."""
    out, batch = [], []

    def flush():
        if batch:
            out.append("@'\n" + "\n".join(batch) + "\n'@ | calmsynth batch --live -")
            batch.clear()

    for line in lines:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        words = line.split(None, 1)
        if words[0] in READ_ONLY:
            continue
        if words[0] in ("new", "load", "save"):
            flush()
            # `new` alone starts afresh; its file is named for the tutorial.
            name = file_name(words[1].strip().strip('"')) if len(words) > 1 else f"{title}.calmsynth"
            if words[0] == "new":
                out.append(f'calmsynth new --force "{name}"')
                out.append(f'calmsynth load --live "{name}"')
            else:
                out.append(f'calmsynth {words[0]} --live "{name}"')
            continue
        batch.append(line)
    flush()
    return "\n".join(out)


def button(label, commands):
    data = html.escape(commands, quote=True).replace("\n", "&#10;")
    return f'<p><button type="button" class="copy-commands" data-commands="{data}">{html.escape(label)}</button></p>'


def tutorial_page(text, title):
    """The tutorial with each block a button. The first heading is the page's; the button for
    the whole tutorial follows its opening paragraph."""
    lines = text.split("\n")
    out, blocks, every, heading, inside, block = [], [], [], None, False, []
    counts = collections.Counter()
    for line in lines:
        if inside:
            if line.startswith("```"):
                inside = False
                commands = runnable(block, title)
                blocks.append(commands)
                every += block
                counts[heading] += 1
                label = f"Copy {heading}" + (f", part {counts[heading]}" if counts[heading] > 1 else "")
                out.append(button(label, commands))
            else:
                block.append(line)
            continue
        if line.startswith("```calmsynth"):
            inside, block = True, []
            continue
        match = re.match(r"^#{2,} (.*)", line)
        if match:
            heading = match.group(1).strip()
        out.append(line)
    whole = button("Copy the whole tutorial", runnable(every, title))
    # After the opening paragraph: the first blank line after the first non-heading text.
    for i, line in enumerate(out):
        if i > 0 and line.strip() and not line.startswith("#"):
            j = i
            while j < len(out) and out[j].strip():
                j += 1
            out[j:j] = ["", whole]
            break
    return "\n".join(out), len(blocks)


def tutorial_pages(factory):
    chapters, stats = [], collections.Counter()
    for folder, title in TUTORIALS:
        where = os.path.join(factory, "tutorials", folder)
        if not os.path.isdir(where):
            continue
        names = sorted(f for f in os.listdir(where) if f.endswith(".md"))
        pages = []
        for name in names:
            with open(os.path.join(where, name), encoding="utf-8") as file:
                text = file.read()
            first = re.search(r"^# (.*)$", text, re.MULTILINE)
            page_title = first.group(1).strip() if first else name[:-3]
            page, blocks = tutorial_page(text, page_title)
            path = f"tutorials/{slug(folder)}/{slug(name[:-3])}.md"
            write(os.path.join(SRC, path), page)
            pages.append((page_title, path))
            stats["tutorials"] += 1
            stats["steps"] += blocks
            stats["saves"] += len(re.findall(r"^save ", text, re.MULTILINE))
            stats["commands"] += sum(
                1
                for block in re.findall(r"```calmsynth\n(.*?)```", text, re.DOTALL)
                for line in block.split("\n")
                if line.strip() and not line.strip().startswith("#")
            )
        index = [f"# {title}", "", f"{len(pages)} tutorials.", ""]
        index += [f"* [{t}]({os.path.basename(p)})" for t, p in pages]
        index_path = f"tutorials/{slug(folder)}/index.md"
        write(os.path.join(SRC, index_path), "\n".join(index) + "\n")
        chapters.append((title, index_path, pages))
    return chapters, stats


# ---------------------------------------------------------------------------------------------
# Statistics

# Converted plugins' flows and banks, left out of the book until their makers give leave (Rory,
# 16 October 2026): their folders in patches/flows and their flow files' first words.
WITHHELD = {"kruudster", "crio", "rmpx", "bleep"}

# Kinds every patch has, and the parts of a patch the player does not insert as modules.
NOT_COUNTED = {"output", "note", "midi notes", "voice sum", "summed voices", "modulation", "control"}


def factory_stats(factory):
    stats = {"folders": collections.Counter(), "kinds": collections.Counter()}
    largest = (0, "")
    modules = modulations = connections = macros = 0
    patches = 0
    for top, dirs, files in os.walk(os.path.join(factory, "patches")):
        if os.path.basename(os.path.dirname(top)) == "flows" or os.path.basename(top) == "flows":
            dirs[:] = [d for d in dirs if d.lower() not in WITHHELD]
        for name in files:
            if not name.endswith(".calmsynth"):
                continue
            path = os.path.join(top, name)
            try:
                with open(path, encoding="utf-8") as file:
                    document = json.load(file)
            except (OSError, ValueError):
                continue
            patches += 1
            folder = os.path.relpath(top, os.path.join(factory, "patches")).replace("\\", "/").split("/")[0]
            stats["folders"][folder] += 1
            # A flow's modules are the patch's, each marked with the flow it is in.
            everything = document.get("modules") or []
            these = [m for m in everything if m.get("kind") not in NOT_COUNTED]
            modules += len(these)
            modulations += sum(1 for m in everything if m.get("kind") == "modulation")
            for module in these:
                stats["kinds"][module["kind"]] += 1
            connections += len(document.get("connections") or [])
            macros += sum(1 for m in these if m["kind"] == "macro")
            if len(these) > largest[0]:
                largest = (len(these), name[: -len(".calmsynth")])
    stats.update(patches=patches, modules=modules, modulations=modulations, connections=connections, macros=macros, largest=largest)
    stats["flows"] = len([
        f
        for f in os.listdir(os.path.join(factory, "flows"))
        if f.endswith(".calmflow") and f.split()[0].lower() not in WITHHELD
    ])
    stats["wavetables"] = len(os.listdir(os.path.join(factory, "wavetables")))
    return stats


def code_stats():
    rust = csharp = tests = 0
    skip = {"target", "target-alt", "build", "bin", "obj", ".git"}
    for top, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in skip]
        for name in files:
            path = os.path.join(top, name)
            if name.endswith(".rs"):
                with open(path, encoding="utf-8", errors="replace") as file:
                    text = file.read()
                rust += text.count("\n")
                tests += len(re.findall(r"#\[test\]", text))
            elif name.endswith(".cs"):
                with open(path, encoding="utf-8", errors="replace") as file:
                    text = file.read()
                csharp += text.count("\n")
                tests += len(re.findall(r"\[(?:Fact|Test|TestMethod|Theory)\b", text))
    git = lambda *args: subprocess.run(["git", "-C", ROOT, *args], capture_output=True, text=True).stdout.strip()
    return {
        "rust": rust,
        "csharp": csharp,
        "tests": tests,
        "commits": int(git("rev-list", "--count", "HEAD") or 0),
        "commit": git("rev-parse", "--short", "HEAD"),
        "first": git("log", "--reverse", "--format=%as", "--max-parents=0").split("\n")[0],
    }


def thousands(n):
    return f"{n:,}"


def statistics_page(entries, factory, tutorials):
    groups = grouped(entries)
    inputs = sum(len(merged_parts(g, "inputs")) for g in groups)
    outputs = sum(len(merged_parts(g, "outputs")) for g in groups)
    settings = sum(len(merged_parts(g, "settings")) for g in groups)
    choices = sum(
        len(p["value"]["options"])
        for g in groups
        for p in merged_parts(g, "settings")
        if p["value"]["kind"] == "choice"
    )
    by_category = collections.Counter(page_of(e) for e in entries)
    code = code_stats()
    pairs = inputs * outputs
    most_used = factory["kinds"].most_common(8)
    chain = len(entries) ** 4

    lines = [
        "# Statistics",
        "",
        f"Counted on {date.today().isoformat()}, from commit {code['commit']}. Every number on this page is "
        "recounted whenever the book is built.",
        "",
        "## 14.1. The engine",
        "",
        f"* {len(groups)} kinds of module, inserted under {len(entries)} names.",
        f"* {thousands(inputs)} inputs, {thousands(outputs)} outputs and {thousands(settings)} settings across them, "
        f"every one described. The settings offer {thousands(choices)} choices between them.",
    ]
    lines += [f"* {title}: {by_category[key]}." for key, title in CATEGORIES if by_category[key]]
    lines += [
        f"* {thousands(pairs)} ways to make a single connection, from any output of any kind to any input of any kind.",
        f"* {thousands(chain)} different chains of four modules, before a single number is set.",
        "",
        "## 14.2. The factory library",
        "",
        f"* {thousands(factory['patches'])} patches, holding {thousands(factory['modules'])} modules and "
        f"{thousands(factory['connections'])} connections.",
        f"* {thousands(factory['modulations'])} modulations and {thousands(factory['macros'])} macros.",
    ]
    names = dict(TUTORIALS, flows="Flows", **{"static master expansion": "StaticMaster expansion"})
    lines += [
        f"* {names.get(folder, folder)}: {count} patches." for folder, count in sorted(factory["folders"].items())
    ]
    lines += [
        f"* {factory['flows']} flows and {factory['wavetables']} wavetables.",
        f"* The largest patch: {factory['largest'][1]}, {thousands(factory['largest'][0])} modules.",
        "* The kinds of module the library uses most, after the ones every patch has: "
        + "; ".join(f"{name.rsplit('/', 1)[-1]}, {thousands(count)}" for name, count in most_used)
        + ".",
        "",
        "## 14.3. The tutorials",
        "",
        f"* {tutorials['tutorials']} tutorials, in {thousands(tutorials['steps'])} steps of {thousands(tutorials['commands'])} commands.",
        f"* {tutorials['saves']} patches built by them, every one replayed against the shipped file before a release.",
        "",
        "## 14.4. The code",
        "",
        f"* {thousands(code['rust'])} lines of Rust: the DSP, the engine, the plugin and the command line.",
        f"* {thousands(code['csharp'])} lines of C#: the controller.",
        f"* {thousands(code['tests'])} tests.",
        f"* {thousands(code['commits'])} commits since {code['first']}.",
        "",
    ]
    write(os.path.join(SRC, "statistics.md"), "\n".join(lines))


# ---------------------------------------------------------------------------------------------

def summary(modules, tutorials):
    with open(os.path.join(BOOK, "SUMMARY.in.md"), encoding="utf-8") as file:
        text = file.read()
    module_lines = "\n".join(f"    - [{title}]({path})" for title, path in modules)
    tutorial_lines = []
    for title, index, pages in tutorials:
        tutorial_lines.append(f"    - [{title}]({index})")
        tutorial_lines += [f"        - [{t}]({p})" for t, p in pages]
    text = text.replace("{{modules}}", module_lines).replace("{{tutorials}}", "\n".join(tutorial_lines))
    write(os.path.join(SRC, "SUMMARY.md"), text)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--calmsynth", default=os.path.join(ROOT, "target", "release", "calmsynth.exe"))
    parser.add_argument(
        "--factory", default=os.path.join(os.path.dirname(ROOT), "CalmSynth-Factory")
    )
    args = parser.parse_args()
    if not os.path.isdir(args.factory):
        sys.exit(f"No factory library at {args.factory}; give --factory.")

    for generated in ("modules", "tutorials"):
        shutil.rmtree(os.path.join(SRC, generated), ignore_errors=True)
    entries = kinds(args.calmsynth)
    modules = module_pages(entries)
    tutorials, tutorial_counts = tutorial_pages(args.factory)
    statistics_page(entries, factory_stats(args.factory), tutorial_counts)
    summary(modules, tutorials)
    print(f"{len(modules)} module pages, {tutorial_counts['tutorials']} tutorials.")


if __name__ == "__main__":
    main()
