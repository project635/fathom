#!/usr/bin/env python3
"""Generate crates/fathom-core/src/voltage_boards.rs from LibreHardwareMonitor.

Reads the Nuvoton board tables (GetNuvotonConfigurationD/F in
SuperIOHardware.cs) and the board-name list (Identification.cs) of a
LibreHardwareMonitor checkout and writes them as Rust data. The output keeps
LibreHardwareMonitor's own numbers (input index, Ri, Rf, Vf); voltages.rs
converts the Linux reading to LHM's unscaled 8 mV value first, so the
formula is applied exactly as LHM applies it.

Blocks with conditions or loops (if/for/foreach) are skipped and listed, so
nothing is ported that could depend on runtime state.

Usage: port-lhm-voltages.py <LibreHardwareMonitor checkout> <commit> <output.rs>
"""
import re
import sys
from pathlib import Path

lhm, commit, out = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
mb = lhm / "LibreHardwareMonitorLib/Hardware/Motherboard"
src = (mb / "SuperIOHardware.cs").read_text(encoding="utf-8-sig").split("\n")
ident = (mb / "Identification.cs").read_text(encoding="utf-8-sig")

# --- Board names: Model enum -> SMBIOS board product names ------------------------------
models: dict[str, list[str]] = {}
pending: list[str] = []
in_get_model = False
for line in ident.split("\n"):
    if "public static Model GetModel" in line:
        in_get_model = True
    if not in_get_model:
        continue
    m = re.search(r'name\.Equals\("([^"]+)"', line)
    if m:
        pending.append(m.group(1))
    m = re.search(r"return Model\.(\w+);", line)
    if m:
        models.setdefault(m.group(1), []).extend(pending)
        pending = []

# --- Vendors: Manufacturer enum -> board vendor prefixes (GetManufacturer) ---------------
vendors: dict[str, list[str]] = {}
pending = []
for line in ident.split("\n"):
    if "public static Model GetModel" in line:
        break
    m = re.search(r'name\.(?:Equals|StartsWith)\("([^"]+)"', line)
    if m:
        pending.append(m.group(1).lower())
    m = re.search(r"return Manufacturer\.(\w+);", line)
    if m:
        vendors.setdefault(m.group(1), []).extend(pending)
        pending = []

# --- Board tables ------------------------------------------------------------------------
def body(fn: str) -> list[str]:
    start = next(i for i, l in enumerate(src) if f"private static void {fn}(" in l)
    end = next(i for i in range(start + 1, len(src)) if "private static void " in src[i])
    return src[start:end]

NUM = r"-?\d+(?:\.\d+)?f?"

def voltage_args(text: str):
    """(name, index, ri, rf, vf, hidden) from a `new Voltage(...)` argument list."""
    m = re.match(r'\s*"([^"]*)"\s*,\s*(\d+)\s*(.*)$', text)
    if not m:
        return None
    name, index, rest = m.group(1), int(m.group(2)), m.group(3)
    named = dict(re.findall(r"(ri|rf|vf|hidden)\s*:\s*(" + NUM + r"|true|false)", rest))
    if named:
        f = lambda k, d: float(named[k].rstrip("f")) if k in named else d
        return name, index, f("ri", 0.0), f("rf", 1.0), f("vf", 0.0), named.get("hidden") == "true"
    parts = [p.strip() for p in rest.lstrip(",").split(",") if p.strip()]
    hidden = bool(parts) and parts[-1] in ("true", "false") and parts.pop() == "true"
    nums = [float(p.rstrip("f")) for p in parts]
    ri, rf, vf = (nums + [0.0, 1.0, 0.0][len(nums):])[:3] if nums else (0.0, 1.0, 0.0)
    if len(nums) == 1:
        raise ValueError(f"unexpected single number in Voltage({text})")
    return name, index, ri, rf, vf, hidden

# Comments in LHM that say a rail's numbers are not right: leave it unscaled.
DOUBTFUL = re.compile(r"//.*(wrong|does not match|doesn't match|not match|unknown|verify)", re.I)

def guarded_voltage(lines: list[str], i: int) -> bool:
    """True if the if/for/foreach/while/else at lines[i] controls a v.Add."""
    s = lines[i].strip()
    j = i + 1
    if "{" in s:  # body on the same line
        depth, k = s.count("{") - s.count("}"), i
        text = s
        while depth > 0 and k + 1 < len(lines):
            k += 1
            text += lines[k]
            depth += lines[k].count("{") - lines[k].count("}")
        return "v.Add(" in text
    while j < len(lines) and not lines[j].strip():
        j += 1
    if j < len(lines) and lines[j].strip().startswith("{"):
        depth, k, text = 0, j, ""
        while k < len(lines):
            text += lines[k]
            depth += lines[k].count("{") - lines[k].count("}")
            if depth == 0:
                break
            k += 1
        return "v.Add(" in text
    return j < len(lines) and "v.Add(" in lines[j]

def blocks(fn: str, family: str):
    found, skipped = [], []
    lines = body(fn)
    manufacturer, labels, rails, complex_ = None, [], [], False
    for i, line in enumerate(lines):
        s = line.strip()
        m = re.match(r"case Manufacturer\.(\w+):", s)
        if m:
            manufacturer, labels, rails, complex_ = m.group(1), [], [], False
            continue
        m = re.match(r"case Model\.(\w+):", s)
        if m:
            if rails:  # a new case after statements without break: a new block
                labels, rails, complex_ = [], [], False
            labels.append(m.group(1))
            continue
        if s.startswith("default:"):
            labels, rails, complex_ = ["default"], [], False
            continue
        if re.match(r"(if|for|foreach|while|else)\b", s):
            complex_ = complex_ or guarded_voltage(lines, i)
            continue
        m = re.search(r"v\.Add\(new Voltage\((.*)\)\);", s)
        if m:
            args = voltage_args(m.group(1))
            if DOUBTFUL.search(s):
                args = args[:5] + (True,)  # treat as hidden: LHM doubts it
            rails.append(args)
            continue
        if s.startswith("break;") or s.startswith("return;"):
            if labels and rails and manufacturer:
                entry = (manufacturer, [l for l in labels if l != "default"], family, rails)
                if "default" in labels:
                    pass  # vendor-wide fallbacks are not board-specific
                elif complex_:
                    skipped.append(entry)
                else:
                    found.append(entry)
            labels, rails, complex_ = [], [], False
    return found, skipped

d, d_skip = blocks("GetNuvotonConfigurationD", "Nct6779Plus")
f, f_skip = blocks("GetNuvotonConfigurationF", "Nct6775Family")

# --- Names and nominal values in Fathom's terms -----------------------------------------
def rail_name(n: str) -> str:
    k = n.lower().replace(" ", "")
    if k in ("vcore", "cpuvcore", "cpucore"):
        return "CPU core"
    if k in ("cmosbattery", "vbat", "vbattery", "battery"):
        return "CMOS battery"
    if k in ("+3vstandby", "3vsb", "+3.3vstandby", "3vstandby", "+3vsb", "+3.3vsb"):
        return "+3.3V standby"
    if k in ("+5vstandby", "5vsb", "+5vsb"):
        return "+5V standby"
    return n

NOMINAL = {"+12V": 12.0, "+5V": 5.0, "+3.3V": 3.3, "+3.3V standby": 3.3, "+5V standby": 5.0, "AVCC": 3.3, "AVSB": 3.3, "3VCC": 3.3}

def rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

def f64(x: float) -> str:
    return repr(float(x))

boards, missing = [], []
for manufacturer, labels, family, rails in d + f:
    names = sorted({n for l in labels for n in models.get(l, [])})
    if not names:
        missing.extend(labels)
        continue
    if manufacturer not in vendors:
        missing.append(manufacturer)
        continue
    keep = []
    for name, index, ri, rf, vf, hidden in rails:
        if hidden or re.match(r"(Voltage|Unused|#)\s*#?\d*", name):
            continue  # LHM hides it, or its purpose is unknown: leave the input unscaled
        fname = rail_name(name)
        nominal = NOMINAL.get(fname)
        keep.append(f"Rail::lhm({index}, {rust_str(fname)}, {f64(ri)}, {f64(rf)}, {f64(vf)}, {'Some(' + f64(nominal) + ')' if nominal else 'None'})")
    if keep:
        boards.append((manufacturer, names, family, keep, labels))

lines = [
    "// Generated by tools/port-lhm-voltages.py; do not edit by hand.",
    "//",
    f"// Source: LibreHardwareMonitor (https://github.com/LibreHardwareMonitor/LibreHardwareMonitor),",
    f"// commit {commit}: GetNuvotonConfigurationD/F in SuperIOHardware.cs and board",
    "// names in Identification.cs. Like its source, this file is licensed under",
    "// the Mozilla Public License 2.0 (https://mozilla.org/MPL/2.0/).",
    "//",
    "// Numbers are LibreHardwareMonitor's: input index, Ri, Rf, Vf (volts) on the",
    "// chip's unscaled 8 mV reading; voltages.rs converts the Linux value first.",
    "",
    "use crate::voltages::{Board, Family, Rail};",
    "",
    f"/// {len(boards)} board layouts ({sum(len(b[1]) for b in boards)} board names).",
    "pub static BOARDS: &[Board] = &[",
]
for manufacturer, names, family, keep, labels in boards:
    lines.append(f"    // {manufacturer}: {', '.join(labels)}")
    lines.append("    Board {")
    lines.append(f"        vendors: &[{', '.join(rust_str(v) for v in vendors[manufacturer])}],")
    lines.append(f"        products: &[{', '.join(rust_str(n) for n in names)}],")
    lines.append(f"        family: Family::{family},")
    lines.append("        rails: &[")
    for r in keep:
        lines.append(f"            {r},")
    lines.append("        ],")
    lines.append("    },")
lines.append("];")
out.write_text("\n".join(lines) + "\n")
print(f"boards: {len(boards)}  names: {sum(len(b[1]) for b in boards)}")
print(f"skipped (conditional): {[(m, l) for m, l, _, _ in d_skip + f_skip]}")
print(f"models without a board name: {sorted(set(missing))}")
