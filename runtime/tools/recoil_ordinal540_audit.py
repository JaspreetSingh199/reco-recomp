#!/usr/bin/env python3
"""Collect read-only evidence for Recoil/MFC42 ordinal 540.

Run from the runtime checkout:
    python tools/recoil_ordinal540_audit.py

Writes ~/Desktop/recoil-ordinal540-audit.txt. Does not build, test, execute
the game, modify the checkout, or touch a Wine prefix.
"""
from __future__ import annotations

import datetime
import hashlib
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / "runtime"
EXE = Path("/home/jaspreet/Desktop/HW/Recoil_Game/Recoil.exe")
if not EXE.exists():
    EXE = Path.home() / "Desktop/HW/Recoil_Game/Recoil.exe"
MFC = Path.home() / "Recoil_Extract/msvc_dlls/mfc42.dll"
OUT = Path.home() / "Desktop/recoil-ordinal540-audit.txt"
THUNK_VA = 0x004C5BA0
IAT_VA = 0x004CC3C0

report: list[str] = []

def add(value: object = "") -> None:
    report.append(str(value))

def heading(title: str) -> None:
    add()
    add("=" * 78)
    add(title)
    add("=" * 78)

def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()

def command(args: list[str], cwd: Path | None = None, timeout: int = 180) -> str:
    add("$ " + " ".join(map(str, args)))
    try:
        result = subprocess.run(
            list(map(str, args)), cwd=cwd, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            errors="replace", timeout=timeout, check=False,
        )
        output = result.stdout.rstrip()
        add(output if output else "(no output)")
        add(f"[exit={result.returncode}]")
        return output
    except Exception as error:
        add(f"[command error: {error}]")
        return ""

def contexts(output: str, pattern: str, before: int = 6, after: int = 10) -> None:
    rows = output.splitlines()
    ranges: list[tuple[int, int]] = []
    for index, row in enumerate(rows):
        if re.search(pattern, row, re.IGNORECASE):
            start, end = max(0, index - before), min(len(rows), index + after + 1)
            if ranges and start <= ranges[-1][1]:
                ranges[-1] = (ranges[-1][0], max(ranges[-1][1], end))
            else:
                ranges.append((start, end))
    if not ranges:
        add("(no matches)")
    for start, end in ranges:
        add(f"--- lines {start + 1}-{end} ---")
        add("\n".join(rows[start:end]))

def parse_pe_import() -> None:
    data = EXE.read_bytes()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("invalid PE signature")
    machine = struct.unpack_from("<H", data, pe + 4)[0]
    sections_count = struct.unpack_from("<H", data, pe + 6)[0]
    optional_size = struct.unpack_from("<H", data, pe + 20)[0]
    optional = pe + 24
    magic = struct.unpack_from("<H", data, optional)[0]
    if magic != 0x10B:
        raise ValueError(f"expected PE32 optional header, got {magic:#x}")
    image_base = struct.unpack_from("<I", data, optional + 28)[0]
    section_table = optional + optional_size
    sections = []
    for index in range(sections_count):
        offset = section_table + index * 40
        name = data[offset:offset + 8].split(b"\0")[0].decode(errors="replace")
        virtual_size, virtual_address, raw_size, raw_pointer = struct.unpack_from(
            "<IIII", data, offset + 8
        )
        sections.append((name, virtual_address, virtual_size, raw_size, raw_pointer))

    def rva_to_offset(rva: int) -> int:
        if rva < struct.unpack_from("<I", data, optional + 60)[0]:
            if rva < len(data):
                return rva
            raise ValueError(f"header RVA outside file: {rva:#x}")
        for name, va, virtual_size, raw_size, raw_pointer in sections:
            span = max(virtual_size, raw_size)
            if va <= rva < va + span:
                delta = rva - va
                if delta >= raw_size:
                    raise ValueError(f"RVA {rva:#x} is in zero-fill tail of {name}")
                offset = raw_pointer + delta
                if offset >= len(data):
                    raise ValueError(f"RVA {rva:#x} maps outside file")
                return offset
        raise ValueError(f"unmapped RVA {rva:#x}")

    import_rva = struct.unpack_from("<I", data, optional + 96 + 8)[0]
    add(f"Machine: {machine:#06x}; image base: {image_base:#010x}")
    add(f"Import directory RVA: {import_rva:#x}")
    for name, va, vs, rs, rp in sections:
        add(f"section {name}: RVA={va:#x} virtual={vs:#x} raw={rs:#x} file={rp:#x}")

    for descriptor_index in range(4096):
        descriptor_rva = import_rva + descriptor_index * 20
        descriptor_offset = rva_to_offset(descriptor_rva)
        oft, timestamp, forwarder, name_rva, first_thunk = struct.unpack_from(
            "<IIIII", data, descriptor_offset
        )
        if not any((oft, timestamp, forwarder, name_rva, first_thunk)):
            break
        dll_name = data[rva_to_offset(name_rva):].split(b"\0", 1)[0].decode(
            errors="replace"
        )
        if dll_name.lower() != "mfc42.dll":
            continue

        add(f"MFC42 descriptor: ILT RVA={oft:#x}; IAT RVA={first_thunk:#x}")
        for index in range(4096):
            thunk_rva = oft + index * 4
            value = struct.unpack_from("<I", data, rva_to_offset(thunk_rva))[0]
            if value == 0:
                add(f"ILT terminator index: {index}")
                break
            if value & 0x80000000:
                ordinal = value & 0xFFFF
                if ordinal == 540:
                    slot_rva = first_thunk + index * 4
                    slot_file = rva_to_offset(slot_rva)
                    slot_value = struct.unpack_from("<I", data, slot_file)[0]
                    add("ORDINAL 540 CONFIRMED")
                    add(f"index: {index}")
                    add(f"ILT raw value: {value:#010x}")
                    add(f"ILT RVA/file offset: {thunk_rva:#x}/{rva_to_offset(thunk_rva):#x}")
                    add(f"IAT RVA/VA/file offset: {slot_rva:#x}/{image_base + slot_rva:#x}/{slot_file:#x}")
                    add(f"on-disk IAT DWORD: {slot_value:#010x}")
            elif index < 8:
                name_offset = rva_to_offset(value)
                hint = struct.unpack_from("<H", data, name_offset)[0]
                symbol = data[name_offset + 2:].split(b"\0", 1)[0].decode(errors="replace")
                add(f"ILT[{index}] named import hint={hint} name={symbol}")
        return
    raise ValueError("MFC42 descriptor not found")

heading("REPORT")
add(f"Generated: {datetime.datetime.now().astimezone().isoformat()}")
add(f"Python: {sys.version}")
add(f"Repository root: {ROOT}")
add(f"Retail executable: {EXE}")
add(f"MFC42 candidate: {MFC}")
add("Scope: read-only static inspection; no build/test/probe/CI.")

heading("INPUT FILES")
for path in (EXE, MFC):
    if path.is_file():
        add(f"{path}: {path.stat().st_size} bytes; SHA-256 {sha256(path)}")
    else:
        add(f"MISSING: {path}")

heading("TOOLS")
for tool in ("objdump", "llvm-objdump", "llvm-readobj", "rg", "git"):
    add(f"{tool}: {shutil.which(tool) or 'not found'}")

heading("PE IMPORT TABLE — ORDINAL 540")
if EXE.is_file():
    try:
        parse_pe_import()
    except Exception as error:
        add(f"PE parser error: {error}")

heading("RECOIL MFC42 IMPORT LIST")
if EXE.is_file() and shutil.which("llvm-objdump"):
    output = command(["llvm-objdump", "-p", str(EXE)])
    contexts(output, r"MFC42\.DLL|^\s*540\s*$", 8, 12)

heading("RECOIL IMPORT THUNK AND ALL CALLS")
if EXE.is_file() and shutil.which("objdump"):
    output = command(["objdump", "-d", "-Mintel", str(EXE)])
    contexts(output, r"4c5ba0|4cc3c0", 8, 12)
    add("All direct calls to thunk 0x004c5ba0:")
    contexts(output, r"call\s+0x4c5ba0", 6, 10)

heading("RECOIL EARLY CALLER")
if EXE.is_file() and shutil.which("objdump"):
    command(["objdump", "-d", "-Mintel", "--start-address=0x406f80",
             "--stop-address=0x4070b0", str(EXE)])

heading("RECOIL CONSTRUCTOR CALLER")
if EXE.is_file() and shutil.which("objdump"):
    command(["objdump", "-d", "-Mintel", "--start-address=0x417350",
             "--stop-address=0x417450", str(EXE)])

heading("MFC42 EXPORT 540")
if MFC.is_file() and shutil.which("llvm-readobj"):
    output = command(["llvm-readobj", "--coff-exports", str(MFC)])
    contexts(output, r"Ordinal:\s*540", 8, 12)

heading("MFC42 CODE AROUND EXPORT 540")
if MFC.is_file() and shutil.which("objdump"):
    command(["objdump", "-d", "-Mintel", "--start-address=0x5f4032c0",
             "--stop-address=0x5f403400", str(MFC)])

heading("MFC42 GLOBAL POINTER DATA")
if MFC.is_file() and shutil.which("objdump"):
    command(["objdump", "-s", "--start-address=0x5f4c86a0",
             "--stop-address=0x5f4c86e0", str(MFC)])
    output = command(["objdump", "-d", "-Mintel", str(MFC)])
    contexts(output, r"5f4c86c4|5f4c86bc", 8, 12)

heading("MFC42 BASE RELOCATIONS")
if MFC.is_file() and shutil.which("llvm-readobj"):
    command(["llvm-readobj", "--coff-basereloc", str(MFC)])

heading("RUNTIME PROVIDER/DISPATCH SOURCE REFERENCES")
if RUNTIME.is_dir() and shutil.which("rg"):
    command(["rg", "-n", "-C", "4",
             "ProviderNotRegistered|invoke_provider_boundary|"
             "GuestCallRegistry|MFC42|CrtEhProlog",
             str(RUNTIME / "src")], cwd=ROOT)

heading("GIT STATE — READ ONLY")
if ROOT.is_dir() and shutil.which("git"):
    for args in (["branch", "--show-current"], ["status", "--short", "--branch"],
                 ["log", "-8", "--oneline", "--decorate"]):
        command(["git", *args], cwd=ROOT)

heading("END")
add("No repository files were modified by this script.")
add("No game executable, Wine prefix, assets, saves, build, tests, or CI were touched.")

OUT.parent.mkdir(parents=True, exist_ok=True)
OUT.write_text("\n".join(report) + "\n", encoding="utf-8")
print(f"Audit written to: {OUT}")
print(f"Bytes: {OUT.stat().st_size:,}")
