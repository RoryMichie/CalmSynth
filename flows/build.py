"""Builds analog flows from their scripts: python flows/build.py juno106 [more...] runs
flows/<name>.py, which writes flows/<name>.batch.txt, then builds it with calmsynth into
flows/<name>.calmflow, the flow named in the batch's second line. Save flow records where it
saved to, a path on this machine, so that is taken out of the file again; inserting a flow
records the file it is inserted from."""

import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CALMSYNTH = os.path.join(ROOT, "target", "release", "calmsynth.exe")

for name in sys.argv[1:]:
    subprocess.run([sys.executable, os.path.join(HERE, f"{name}.py")], check=True, cwd=ROOT)
    batch = os.path.join(HERE, f"{name}.batch.txt")
    named = re.search(r'insert flow free --name (?:"([^"]+)"|(\S+))', open(batch, encoding="utf-8").read())
    flow = named.group(1) or named.group(2)
    patch = os.path.join(tempfile.mkdtemp(), "x.calmsynth")
    subprocess.run([CALMSYNTH, "new", patch], check=True, capture_output=True)
    made = subprocess.run([CALMSYNTH, "batch", batch, "--patch", patch], capture_output=True, text=True)
    if made.returncode != 0:
        print(made.stdout[-3000:], made.stderr[-3000:])
        sys.exit(f"{name}: the batch was refused")
    saved = os.path.join(HERE, f"{name}.calmflow")
    subprocess.run([CALMSYNTH, "save-flow", flow, saved, "--patch", patch], check=True, capture_output=True)
    with open(saved, "rb") as file:
        text = file.read()
    with open(saved, "wb") as file:
        file.write(re.sub(rb'("file": )"(?:\\.|[^"\\])*\.calmflow"', rb'\1""', text))
    print(f"{name}: {flow} built, {sum(1 for l in open(batch, encoding='utf-8') if l.startswith('insert'))} modules")
