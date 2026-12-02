"""An import against the import before it, preset by preset (docs/cli/importing.md, section 4).

Each preset of a folder is imported by two builds of the command line, each import is rendered
with the same phrase, and the two renderings are compared: subtracted, for a change that should
leave the sound as it was, and by their band levels, for one that moves it a little (a curve made
more exact) and so leaves the phase behind. Nothing is kept but a line of results a preset, so a
corpus of thousands needs no room.

  python tools/import_ab.py run <presets folder> <before.exe> <after.exe> <out.jsonl>
         [--every N] [--offset K] [--only <kind>] [--match <text>] [--workers W] [--notes <notes>]
  python tools/import_ab.py report <out.jsonl> [--worst N]

Keep the build before as a copy of target/release/calmsynth.exe made before the change. A kind is
an FXP's plugin id ("XfsX" Serum, "cjs3" Surge XT) or, for any other file, its extension. The
phrase has a gap between its notes: a release and a press on one sample are not ordered alike by
every note module (docs/bugs/release-and-press-on-one-sample.md). Needs numpy.
"""
import argparse, collections, json, os, shutil, struct, subprocess, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor

import numpy as np

NOTES = "C3:0.6 _:0.05 G3:0.5 _:0.05 C3+E3:0.7"
EXTENSIONS = (".fxp", ".syx")
# The kinds of module an import is judged by the number of.
COUNTED = ("gain", "pan", "dry wet", "lookup table", "formula", "flow")


def presets(root):
    found = []
    for folder, _, files in os.walk(root):
        for name in files:
            extension = os.path.splitext(name)[1].lower()
            if extension not in EXTENSIONS:
                continue
            path = os.path.join(folder, name)
            kind = extension[1:]
            if extension == ".fxp":
                try:
                    with open(path, "rb") as file:
                        kind = file.read(20)[16:20].decode("latin1")
                except OSError:
                    continue
            found.append((path, kind))
    found.sort(key=lambda preset: preset[0].lower())
    return found


def read_wav(path):
    """A WAV file's samples, its channels one after another in each frame, from -1 to 1; one
    channel is given twice, so that every file is of two."""
    data = open(path, "rb").read()
    at, channels, bits, tag, samples = 12, 2, 32, 3, b""
    while at + 8 <= len(data):
        chunk, size = data[at:at + 4], struct.unpack_from("<I", data, at + 4)[0]
        if chunk == b"fmt ":
            tag, channels, _, _, _, bits = struct.unpack_from("<HHIIHH", data, at + 8)
            if tag == 65534 and size >= 26:
                tag = struct.unpack_from("<H", data, at + 8 + 24)[0]
        if chunk == b"data":
            samples = data[at + 8:at + 8 + size]
            break
        at += 8 + size + (size & 1)
    if tag == 3 and bits == 32:
        sound = np.frombuffer(samples, dtype="<f4")
    elif bits == 16:
        sound = np.frombuffer(samples, dtype="<i2") / 32768
    elif bits == 24:
        raw = np.frombuffer(samples, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        sound = (raw[:, 0] | (raw[:, 1] << 8) | (raw[:, 2].astype(np.int8).astype(np.int32) << 16)) / 8388608
    elif bits == 32:
        sound = np.frombuffer(samples, dtype="<i4") / 2147483648
    else:
        raise ValueError(f"a WAV of format {tag} at {bits} bits is not read")
    if channels == 1:
        sound = np.repeat(sound, 2)
    return sound.astype(np.float64)


def db(amplitude):
    return -200.0 if amplitude <= 1e-10 else 20 * np.log10(amplitude)


BANDS = None


def bands(sound):
    """The level of a sound in 27 bands of a third of an octave from 40 Hz, every 43 ms, in dB."""
    global BANDS
    mono = sound.reshape(-1, 2).mean(axis=1)
    size, hop = 4096, 2048
    if len(mono) < size:
        mono = np.pad(mono, (0, size - len(mono)))
    frames = 1 + (len(mono) - size) // hop
    window = np.hanning(size)
    power = np.abs(np.fft.rfft(np.stack([mono[k * hop:k * hop + size] * window for k in range(frames)]), axis=1)) ** 2
    if BANDS is None:
        hertz = np.fft.rfftfreq(size, 1 / 48000)
        edges = 40 * 2 ** (np.arange(28) / 3)
        BANDS = [(hertz >= low) & (hertz < high) for low, high in zip(edges[:-1], edges[1:])]
    return 10 * np.log10(np.stack([power[:, band].sum(axis=1) for band in BANDS], axis=1) + 1e-12)


def band_levels_apart(a, b):
    """How far apart two sounds are, phase aside: the mean and the 99th percentile of the
    difference in dB between their band levels, over the cells within 50 dB of the loudest."""
    one, other = bands(a), bands(b)
    top = max(one.max(), other.max())
    heard = (one > top - 50) | (other > top - 50)
    if not heard.any():
        return 0.0, 0.0
    apart = np.abs(np.maximum(one, top - 50) - np.maximum(other, top - 50))[heard]
    return round(float(apart.mean()), 2), round(float(np.percentile(apart, 99)), 2)


def compare(a, b):
    n = min(len(a), len(b))
    found = {}
    a, b = a[:n], b[:n]
    if not (np.isfinite(a).all() and np.isfinite(b).all()):
        found["nonfinite"] = True
        return found
    level_a, level_b = (np.sqrt(np.mean(x * x)) if n else 0.0 for x in (a, b))
    residue = np.sqrt(np.mean((a - b) ** 2)) if n else 0.0
    found["rms_a"], found["rms_b"] = round(db(level_a), 2), round(db(level_b), 2)
    found["exact"] = bool(residue == 0.0)
    # The residue against the louder of the two, so that a silent side is not a null.
    louder = max(level_a, level_b)
    found["null"] = round(db(residue) - db(louder), 2) if louder > 1e-10 else (-200.0 if residue == 0 else 0.0)
    if louder > 1e-6 and not found["exact"]:
        found["bands"], found["bands_worst"] = band_levels_apart(a, b)
    return found


def one(exe, preset, folder, tag, env, notes):
    patch = os.path.join(folder, tag + ".calmsynth")
    wav = os.path.join(folder, tag + ".wav")
    said = dict(capture_output=True, text=True, env=env, encoding="utf8", errors="replace")
    done = subprocess.run([exe, "import", preset, "-o", patch, "--force"], timeout=120, **said)
    if done.returncode != 0:
        return {"import_error": (done.stderr or done.stdout)[-400:]}, None
    saved = json.load(open(patch, encoding="utf8"))
    kinds = collections.Counter(module["kind"] for module in saved.get("modules", []))
    made = {
        "modules": sum(kinds.values()),
        "kinds": dict(kinds),
        "names": {kind: [m["name"] for m in saved.get("modules", []) if m["kind"] == kind] for kind in COUNTED},
        "bytes": os.path.getsize(patch),
    }
    done = subprocess.run(
        [exe, "-p", patch, "render", "--out", wav, "--notes", notes, "--tail", "1.2", "--no-limiter"], timeout=300, **said
    )
    if done.returncode != 0:
        made["render_error"] = (done.stderr or done.stdout)[-400:]
        return made, None
    return made, read_wav(wav)


def run(args):
    before, after = os.path.abspath(args.before), os.path.abspath(args.after)
    root = os.path.abspath(args.presets)
    todo = list(enumerate(presets(root)))
    if args.only:
        todo = [t for t in todo if t[1][1] == args.only]
    if args.match:
        todo = [t for t in todo if args.match.lower() in t[1][0].lower()]
    todo = todo[args.offset::args.every]
    work = tempfile.mkdtemp(prefix="calmsynth-import-ab-")
    numbers, lock, local = iter(range(10 ** 6)), threading.Lock(), threading.local()

    def job(item):
        index, (preset, kind) = item
        if not hasattr(local, "folder"):
            with lock:
                local.folder = os.path.join(work, f"w{next(numbers)}")
            os.makedirs(local.folder, exist_ok=True)
        # Each worker its own temporary folder: an import's scratch is named for the patch alone.
        env = dict(os.environ, TMP=local.folder, TEMP=local.folder)
        line = {"i": index, "preset": os.path.relpath(preset, root), "kind": kind}
        try:
            line["a"], a = one(before, preset, local.folder, "a", env, args.notes)
            line["b"], b = one(after, preset, local.folder, "b", env, args.notes)
            if a is not None and b is not None:
                line.update(compare(a, b))
        except Exception as error:  # a timeout, a file that would not read
            line["error"] = repr(error)[:300]
        return line

    started = time.time()
    with ThreadPoolExecutor(args.workers) as pool, open(args.out, "w", encoding="utf8") as out:
        for n, line in enumerate(pool.map(job, todo)):
            out.write(json.dumps(line) + "\n")
            if (n + 1) % 500 == 0:
                out.flush()
                print(f"{n + 1} of {len(todo)}, {time.time() - started:.0f} s", flush=True)
    shutil.rmtree(work, ignore_errors=True)
    print(f"{len(todo)} presets in {time.time() - started:.0f} s; python tools/import_ab.py report {args.out}")


def tally(values, edges, names):
    counts = collections.Counter()
    for value in values:
        counts[names[sum(value >= edge for edge in edges)]] += 1
    return ", ".join(f"{name}: {counts[name]}" for name in names)


def report(args):
    lines = [json.loads(line) for line in open(args.results, encoding="utf8")]
    for kind in sorted({line["kind"] for line in lines}):
        rows = [line for line in lines if line["kind"] == kind]
        print(f"== {kind}: {len(rows)} presets")
        failed = collections.Counter()
        for row in rows:
            for side, said in (("before", "a"), ("after", "b")):
                for error in ("import_error", "render_error"):
                    if error in row.get(said, {}):
                        failed[f"{side} {error.replace('_', ' ')}"] += 1
            failed["error"] += "error" in row
            failed["not a number"] += bool(row.get("nonfinite"))
        print("  failures:", {name: count for name, count in failed.items() if count} or "none")
        both = [row for row in rows if "modules" in row.get("a", {}) and "modules" in row.get("b", {})]
        if both:
            modules = [sum(row[side]["modules"] for row in both) / len(both) for side in "ab"]
            size = [sum(row[side]["bytes"] for row in both) / len(both) / 1024 for side in "ab"]
            change = 100 * (modules[1] - modules[0]) / modules[0]
            print(f"  modules a preset: {modules[0]:.1f} to {modules[1]:.1f} ({change:+.1f}%); file {size[0]:.0f} to {size[1]:.0f} KB")
            before, after = collections.Counter(), collections.Counter()
            for row in both:
                before.update(row["a"]["kinds"])
                after.update(row["b"]["kinds"])
            moved = sorted((after[k] - before[k], k) for k in set(before) | set(after) if after[k] != before[k])
            print("  kinds:", ", ".join(f"{k} {before[k]} to {after[k]}" for _, k in moved[:14]) or "as they were")
        heard = [row for row in rows if "null" in row]
        if not heard:
            continue
        exact = sum(1 for row in heard if row.get("exact"))
        nulls = tally(
            [row["null"] for row in heard if not row.get("exact")],
            (-90, -60, -40, -20),
            ("below -90", "-90 to -60", "-60 to -40", "-40 to -20", "above -20"),
        )
        print(f"  subtracted, dB under the louder: the same to the bit: {exact}, {nulls}")
        apart = sum(1 for row in heard if abs(row["rms_a"] - row["rms_b"]) > 0.5 and max(row["rms_a"], row["rms_b"]) > -100)
        print(f"  level apart by more than 0.5 dB: {apart}")
        banded = [row for row in heard if "bands" in row]
        print(
            "  band levels apart, mean dB:",
            tally([row["bands"] for row in banded], (0.1, 0.5, 1, 2, 4), ("under 0.1", "0.1 to 0.5", "0.5 to 1", "1 to 2", "2 to 4", "over 4")),
        )
        for row in sorted(banded, key=lambda row: -row["bands"])[:args.worst]:
            print(
                f"    {row['bands']:5.2f} dB mean, {row['bands_worst']:5.1f} at worst, subtracted {row['null']:6.1f}"
                f"  #{row['i']} {row['preset']}"
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    running = commands.add_parser("run")
    for name in ("presets", "before", "after", "out"):
        running.add_argument(name)
    running.add_argument("--every", type=int, default=1)
    running.add_argument("--offset", type=int, default=0)
    running.add_argument("--only")
    running.add_argument("--match")
    running.add_argument("--workers", type=int, default=14)
    running.add_argument("--notes", default=NOTES)
    reporting = commands.add_parser("report")
    reporting.add_argument("results")
    reporting.add_argument("--worst", type=int, default=12)
    args = parser.parse_args()
    (run if args.command == "run" else report)(args)


if __name__ == "__main__":
    main()
