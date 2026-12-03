#!/usr/bin/env python3
"""Runs every .nes under tests/roms/ through the emulator's --headless mode.

Usage (from the project root):  python nes_tests/run_tests.py [roms_dir]
Searches roms_dir and ALL its subfolders. Default: tests/roms, else roms.
Needs the headless patch applied (see headless_patch.md).
"""
import re, subprocess, sys
from pathlib import Path

root = Path.cwd()
if len(sys.argv) > 1:
    roms_dir = Path(sys.argv[1])
else:  # first of these that exists
    roms_dir = next((d for d in (root / "tests" / "roms", root / "roms") if d.is_dir()), root / "tests" / "roms")

name = re.search(r'^name\s*=\s*"([^"]+)"', (root / "Cargo.toml").read_text(), re.M).group(1)
print("building (release)...")
if subprocess.run(["cargo", "build", "--release", "-q"]).returncode != 0:
    sys.exit("build failed")
exe = next(p for p in (root / "target" / "release").glob("*") if p.stem == name and p.suffix in ("", ".exe"))

roms = sorted(p for p in roms_dir.rglob("*") if p.is_file() and p.suffix.lower() == ".nes")  # recursive, any depth
if not roms:
    sys.exit(f"no .nes files under {roms_dir} (searched all subfolders); pass the folder as an argument")

import os
WALL = int(os.environ.get("NES_TIMEOUT", "120"))  # wall-clock seconds per ROM

counts = {"PASS": 0, "FAIL": 0, "TIMEOUT": 0, "UNSUPPORTED": 0, "CRASH": 0, "SKIPPED": 0}
for rom in roms:
    rel = rom.relative_to(roms_dir)
    try:
        r = subprocess.run([str(exe), "--headless", str(rom)], capture_output=True, timeout=WALL)
    except subprocess.TimeoutExpired:
        counts["TIMEOUT"] += 1; print(f"TIMEOUT  {rel} (wall clock {WALL}s)"); continue
    out = r.stdout.decode("utf-8", "replace")
    err = r.stderr.decode("utf-8", "replace")
    # search anywhere in stdout: stray bytes printed by the bus can share the line
    found = re.findall(r"RESULT (\S+)[ \t]*([^\r\n]*)", out)
    if not found:
        m = re.search(r"Unsupported Mapper ID: (\d+)", err)
        if m:
            counts["UNSUPPORTED"] += 1; print(f"UNSUPPORTED  {rel} (mapper {m.group(1)})")
        else:
            counts["CRASH"] += 1
            last = (err.strip().splitlines() or ["<empty stderr>"])
            print(f"CRASH    {rel} (exit {r.returncode})\n         {last[0] if 'panicked' in last[0] else last[-1]}")
        continue
    code, text = found[-1]
    if code == "0":
        counts["PASS"] += 1; print(f"PASS     {rel}")
    elif code == "NOSIG":
        counts["SKIPPED"] += 1; print(f"SKIPPED  {rel} (no $6000 protocol; check on screen)")
    elif code == "TIMEOUT":
        counts["TIMEOUT"] += 1; print(f"TIMEOUT  {rel} (frame limit)")
    else:
        counts["FAIL"] += 1; print(f"FAIL({code}) {rel}\n         {text}")

print("\n" + ", ".join(f"{v} {k.lower()}" for k, v in counts.items()) + f" (of {len(roms)})")
sys.exit(1 if counts["FAIL"] or counts["TIMEOUT"] or counts["CRASH"] else 0)
