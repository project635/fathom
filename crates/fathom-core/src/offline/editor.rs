//! Hivewright's registry editor on an offline Windows: browse keys, view,
//! add, change and delete values, add and delete keys. Every change is a
//! one-change session in the Undo Center.

use serde::{Deserialize, Serialize};

use super::hivex::{reg, utf16_multi, RawValue};
use super::journal::ChangeSet;
use super::windows::{RegLoc, Registry, Root};

/// A top-level place to browse.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct EditorRoot {
    pub label: String,
    pub loc: RegLoc,
    pub user: Option<String>,
}

/// Where the editor can go: the machine's hives and each user's.
pub fn roots(reg: &Registry) -> Vec<EditorRoot> {
    let mut out = vec![
        EditorRoot { label: r"HKEY_LOCAL_MACHINE\SOFTWARE".into(), loc: RegLoc::new(Root::HKLM, "SOFTWARE"), user: None },
        EditorRoot { label: r"HKEY_LOCAL_MACHINE\SYSTEM".into(), loc: RegLoc::new(Root::HKLM, "SYSTEM"), user: None },
        EditorRoot { label: r"HKEY_USERS\.DEFAULT".into(), loc: RegLoc::new(Root::HKU, ".DEFAULT"), user: None },
    ];
    for u in reg.win.info.users.iter().filter(|u| u.has_hive) {
        out.push(EditorRoot { label: format!("HKEY_CURRENT_USER for {}", u.name), loc: RegLoc::new(Root::HKCU, ""), user: Some(u.sid.clone()) });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct KeyEntry {
    pub name: String,
    pub has_children: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct ValueEntry {
    /// "" is the default value.
    pub name: String,
    /// REG_SZ, REG_DWORD…
    pub type_name: String,
    pub kind: u32,
    /// How regedit shows it.
    pub display: String,
    /// Text to edit (strings as-is, numbers in decimal, binary as hex bytes).
    pub edit: String,
    pub size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct KeyView {
    pub exists: bool,
    pub subkeys: Vec<KeyEntry>,
    pub values: Vec<ValueEntry>,
    /// Last change, Unix seconds.
    #[ts(type = "number | null")]
    pub modified: Option<i64>,
}

pub fn type_name(kind: u32) -> &'static str {
    match kind {
        reg::NONE => "REG_NONE",
        reg::SZ => "REG_SZ",
        reg::EXPAND_SZ => "REG_EXPAND_SZ",
        reg::BINARY => "REG_BINARY",
        reg::DWORD => "REG_DWORD",
        reg::DWORD_BE => "REG_DWORD_BIG_ENDIAN",
        reg::LINK => "REG_LINK",
        reg::MULTI_SZ => "REG_MULTI_SZ",
        8 => "REG_RESOURCE_LIST",
        9 => "REG_FULL_RESOURCE_DESCRIPTOR",
        10 => "REG_RESOURCE_REQUIREMENTS_LIST",
        reg::QWORD => "REG_QWORD",
        _ => "REG_UNKNOWN",
    }
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

pub fn entry(v: &RawValue) -> ValueEntry {
    let (display, edit) = match v.kind {
        reg::SZ | reg::EXPAND_SZ | reg::LINK => {
            let s = v.as_string().unwrap_or_default();
            (s.clone(), s)
        }
        reg::MULTI_SZ => {
            let items = utf16_multi(&v.data);
            (items.join(" "), items.join("\n"))
        }
        reg::DWORD | reg::DWORD_BE | reg::QWORD => match v.as_number() {
            Some(n) => (format!("0x{n:0w$x} ({n})", w = if v.kind == reg::QWORD { 16 } else { 8 }), n.to_string()),
            None => (hex(&v.data), hex(&v.data)),
        },
        _ => (if v.data.is_empty() { "(zero-length binary value)".into() } else { hex(&v.data) }, hex(&v.data)),
    };
    ValueEntry { name: v.name.clone(), type_name: type_name(v.kind).into(), kind: v.kind, display, edit, size: v.data.len() as u32 }
}

/// FILETIME (100 ns since 1601) → Unix seconds.
fn unix(filetime: i64) -> i64 {
    filetime / 10_000_000 - 11_644_473_600
}

pub fn open_key(reg: &mut Registry, loc: &RegLoc, user: Option<&str>) -> KeyView {
    if !reg.exists(loc, user) {
        return KeyView { exists: false, subkeys: vec![], values: vec![], modified: None };
    }
    let mut subkeys: Vec<KeyEntry> = reg
        .subkeys(loc, user)
        .into_iter()
        .map(|name| {
            let has_children = !reg.subkeys(&loc.child(&name), user).is_empty();
            KeyEntry { name, has_children }
        })
        .collect();
    subkeys.sort_by_key(|k| k.name.to_lowercase());
    let mut values: Vec<ValueEntry> = reg.values(loc, user).iter().map(entry).collect();
    values.sort_by_key(|v| (!v.name.is_empty(), v.name.to_lowercase()));
    KeyView { exists: true, subkeys, values, modified: reg.timestamp(loc, user).map(unix) }
}

/// A value from what was typed: text, a number (decimal or 0x hex), lines
/// for REG_MULTI_SZ, or hex bytes for binary types.
pub fn parse_value(name: &str, kind: u32, input: &str) -> Result<RawValue, String> {
    Ok(match kind {
        reg::SZ | reg::EXPAND_SZ => RawValue::string(name, kind, input),
        reg::MULTI_SZ => RawValue {
            name: name.into(),
            kind,
            data: super::hivex::multi_bytes(&input.lines().filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>()),
        },
        reg::DWORD | reg::QWORD => {
            let t = input.trim();
            let n = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                Some(h) => u64::from_str_radix(h, 16),
                None => t.parse::<u64>(),
            }
            .map_err(|_| "Enter a whole number (decimal, or hexadecimal starting with 0x).".to_string())?;
            if kind == reg::DWORD {
                RawValue::dword(name, u32::try_from(n).map_err(|_| "A DWORD is at most 4294967295 (0xffffffff).".to_string())?)
            } else {
                RawValue::qword(name, n)
            }
        }
        _ => {
            let clean: String = input.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
            if !clean.len().is_multiple_of(2) {
                return Err("Enter whole bytes as hexadecimal pairs, e.g. 01 a0 ff.".into());
            }
            let data = (0..clean.len()).step_by(2).map(|i| u8::from_str_radix(&clean[i..i + 2], 16)).collect::<Result<Vec<u8>, _>>().map_err(|_| "Enter bytes as hexadecimal pairs, e.g. 01 a0 ff.".to_string())?;
            RawValue { name: name.into(), kind, data }
        }
    })
}

/// One editor change, journaled on its own.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum EditorChange {
    /// Add or change a value. `old_name` set: a rename (the old one is deleted).
    SetValue { name: String, kind: u32, input: String, old_name: Option<String> },
    DeleteValue { name: String },
    CreateKey { name: String },
    DeleteKey,
}

/// Apply one editor change to the key at `loc`. Returns the Undo Center id.
pub fn change(reg: &mut Registry, data: &std::path::Path, uuid: &str, loc: &RegLoc, user: Option<&str>, c: &EditorChange) -> Result<Option<String>, String> {
    let label = match c {
        EditorChange::SetValue { name, .. } => format!("Editor: set {} in {}", if name.is_empty() { "(Default)" } else { name }, loc.display()),
        EditorChange::DeleteValue { name } => format!("Editor: delete {} in {}", if name.is_empty() { "(Default)" } else { name }, loc.display()),
        EditorChange::CreateKey { name } => format!("Editor: new key {}", loc.child(name).display()),
        EditorChange::DeleteKey => format!("Editor: delete key {}", loc.display()),
    };
    let mut cs = ChangeSet::begin(reg, data, &label, uuid)?;
    match c {
        EditorChange::SetValue { name, kind, input, old_name } => {
            let v = parse_value(name, *kind, input)?;
            if let Some(old) = old_name.as_ref().filter(|o| !o.eq_ignore_ascii_case(name)) {
                cs.delete_value(loc, user, old, "Renamed")?;
            }
            cs.set_value(loc, user, v, "Editor")?;
        }
        EditorChange::DeleteValue { name } => {
            cs.delete_value(loc, user, name, "Editor")?;
        }
        EditorChange::CreateKey { name } => {
            if name.is_empty() || name.contains('\\') {
                return Err("A key name cannot be empty or contain a backslash.".into());
            }
            cs.create_key(&loc.child(name), user, "Editor")?;
        }
        EditorChange::DeleteKey => {
            if !loc.path.contains('\\') && loc.root != Root::HKCU {
                return Err("A whole registry file cannot be deleted.".into());
            }
            if loc.root == Root::HKCU && loc.path.is_empty() {
                return Err("A whole registry file cannot be deleted.".into());
            }
            cs.delete_key(loc, user, "Editor")?;
        }
    }
    cs.finish()
}

#[cfg(test)]
mod tests {
    use super::super::windows::testwin::{fake, SID};
    use super::super::windows::Windows;
    use super::*;

    #[test]
    fn parses_typed_values() {
        assert_eq!(parse_value("a", reg::DWORD, "0x10").unwrap().as_number(), Some(16));
        assert!(parse_value("a", reg::DWORD, "4294967296").is_err());
        assert_eq!(parse_value("a", reg::QWORD, "4294967296").unwrap().as_number(), Some(1 << 32));
        assert_eq!(parse_value("a", reg::BINARY, "01 A0,ff").unwrap().data, vec![1, 0xa0, 0xff]);
        assert!(parse_value("a", reg::BINARY, "0").is_err());
        let m = parse_value("m", reg::MULTI_SZ, "one\ntwo").unwrap();
        assert_eq!(entry(&m).edit, "one\ntwo");
        assert_eq!(entry(&RawValue::dword("d", 255)).display, "0x000000ff (255)");
    }

    #[test]
    fn browse_edit_and_undo() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let data = tempfile::tempdir().unwrap();
        let w = Windows::open(f.root()).unwrap();
        let mut reg = Registry::new(&w, true);
        let r = roots(&reg);
        assert_eq!(r.len(), 5, "{r:?}");
        let user_root = r.iter().find(|x| x.user.as_deref() == Some(SID)).unwrap();
        let k = user_root.loc.child("Software").child("Fathom Test");

        change(&mut reg, data.path(), "U", &user_root.loc.child("Software"), Some(SID), &EditorChange::CreateKey { name: "Fathom Test".into() }).unwrap();
        change(&mut reg, data.path(), "U", &k, Some(SID), &EditorChange::SetValue { name: "Count".into(), kind: reg::DWORD, input: "7".into(), old_name: None }).unwrap();
        let id = change(&mut reg, data.path(), "U", &k, Some(SID), &EditorChange::SetValue { name: "Total".into(), kind: reg::DWORD, input: "8".into(), old_name: Some("Count".into()) }).unwrap().unwrap();
        let v = open_key(&mut reg, &k, Some(SID));
        assert!(v.exists && v.modified.is_some());
        assert_eq!(v.values.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Total"]);
        let sw = open_key(&mut reg, &user_root.loc.child("Software"), Some(SID));
        assert!(sw.subkeys.iter().any(|s| s.name == "Fathom Test"));

        // Undo the rename: Count is back, Total gone.
        crate::offline::journal::undo(&mut reg, data.path(), &id, None, "U").unwrap();
        let v = open_key(&mut reg, &k, Some(SID));
        assert_eq!(v.values.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Count"]);

        assert!(change(&mut reg, data.path(), "U", &RegLoc::new(Root::HKLM, "SOFTWARE"), None, &EditorChange::DeleteKey).is_err());
        change(&mut reg, data.path(), "U", &k, Some(SID), &EditorChange::DeleteKey).unwrap();
        assert!(!open_key(&mut reg, &k, Some(SID)).exists);
    }
}
