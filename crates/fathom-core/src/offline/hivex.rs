//! Windows registry hive files, read and written through libhivex.
//!
//! libhivex (LGPL-2.1, part of libguestfs) is the library Linux uses to edit
//! offline Windows registries; it is loaded at run time (`libhivex.so.0`), so
//! nothing links against it at build time and a system without it only loses
//! the offline registry tools. The image ships it (package `libhivex0`).
//!
//! Lookups by name are case-insensitive, as in Windows. Writes stay in memory
//! until `commit()` writes the whole hive back to its file.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
use std::sync::OnceLock;

pub type Node = usize;
type ValueH = usize;

/// Registry value types (REG_*), as hivex numbers them.
pub mod reg {
    pub const NONE: u32 = 0;
    pub const SZ: u32 = 1;
    pub const EXPAND_SZ: u32 = 2;
    pub const BINARY: u32 = 3;
    pub const DWORD: u32 = 4;
    pub const DWORD_BE: u32 = 5;
    pub const LINK: u32 = 6;
    pub const MULTI_SZ: u32 = 7;
    pub const QWORD: u32 = 11;
}

#[repr(C)]
struct SetValue {
    key: *mut c_char,
    t: c_int,
    len: usize,
    value: *mut c_char,
}

const OPEN_WRITE: c_int = 4;

/// The library's functions, looked up once.
struct Lib {
    open: unsafe extern "C" fn(*const c_char, c_int) -> *mut c_void,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
    root: unsafe extern "C" fn(*mut c_void) -> Node,
    node_name: unsafe extern "C" fn(*mut c_void, Node) -> *mut c_char,
    node_timestamp: unsafe extern "C" fn(*mut c_void, Node) -> i64,
    node_children: unsafe extern "C" fn(*mut c_void, Node) -> *mut Node,
    node_get_child: unsafe extern "C" fn(*mut c_void, Node, *const c_char) -> Node,
    node_values: unsafe extern "C" fn(*mut c_void, Node) -> *mut ValueH,
    node_get_value: unsafe extern "C" fn(*mut c_void, Node, *const c_char) -> ValueH,
    value_key: unsafe extern "C" fn(*mut c_void, ValueH) -> *mut c_char,
    value_value: unsafe extern "C" fn(*mut c_void, ValueH, *mut c_int, *mut usize) -> *mut c_char,
    commit: unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> c_int,
    node_add_child: unsafe extern "C" fn(*mut c_void, Node, *const c_char) -> Node,
    node_delete_child: unsafe extern "C" fn(*mut c_void, Node) -> c_int,
    node_set_value: unsafe extern "C" fn(*mut c_void, Node, *const SetValue, c_int) -> c_int,
    node_set_values: unsafe extern "C" fn(*mut c_void, Node, usize, *const SetValue, c_int) -> c_int,
}

fn lib() -> Result<&'static Lib, String> {
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();
    LIB.get_or_init(load).as_ref().map_err(|e| e.clone())
}

/// A looked-up symbol as the function pointer type of its Lib field.
/// SAFETY: the caller declares the correct C signature; function pointers
/// and data pointers have the same size on Linux.
#[cfg(unix)]
unsafe fn cast<F: Copy>(p: *mut c_void) -> F {
    assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*mut c_void>());
    std::mem::transmute_copy::<*mut c_void, F>(&p)
}

#[cfg(not(unix))]
fn load() -> Result<Lib, String> {
    Err("The offline registry tools run on the Fathom stick only.".into())
}

#[cfg(unix)]
fn load() -> Result<Lib, String> {
    // SAFETY: dlopen/dlsym with NUL-terminated names; each symbol is cast to
    // the signature declared in hivex.h (hivex 1.3).
    unsafe {
        let h = libc::dlopen(c"libhivex.so.0".as_ptr(), libc::RTLD_NOW);
        if h.is_null() {
            return Err("The registry library (libhivex) is not installed.".into());
        }
        macro_rules! sym {
            ($name:literal) => {{
                let p = libc::dlsym(h, concat!($name, "\0").as_ptr() as *const c_char);
                if p.is_null() {
                    return Err(format!("libhivex has no {}", $name));
                }
                cast(p)
            }};
        }
        Ok(Lib {
            open: sym!("hivex_open"),
            close: sym!("hivex_close"),
            root: sym!("hivex_root"),
            node_name: sym!("hivex_node_name"),
            node_timestamp: sym!("hivex_node_timestamp"),
            node_children: sym!("hivex_node_children"),
            node_get_child: sym!("hivex_node_get_child"),
            node_values: sym!("hivex_node_values"),
            node_get_value: sym!("hivex_node_get_value"),
            value_key: sym!("hivex_value_key"),
            value_value: sym!("hivex_value_value"),
            commit: sym!("hivex_commit"),
            node_add_child: sym!("hivex_node_add_child"),
            node_delete_child: sym!("hivex_node_delete_child"),
            node_set_value: sym!("hivex_node_set_value"),
            node_set_values: sym!("hivex_node_set_values"),
        })
    }
}

/// True when libhivex can be loaded.
pub fn available() -> bool {
    lib().is_ok()
}

/// A raw registry value: its name, REG_* type and bytes exactly as stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RawValue {
    pub name: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

/// One open hive file.
pub struct Hive {
    h: *mut c_void,
    lib: &'static Lib,
    writable: bool,
}

// The handle is only used from one thread at a time (callers hold it behind a Mutex).
unsafe impl Send for Hive {}

fn errno_text(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

fn take_string(p: *mut c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: hivex returns a malloc'd NUL-terminated UTF-8 string; we free it.
    unsafe {
        let s = CStr::from_ptr(p).to_string_lossy().into_owned();
        libc::free(p as *mut c_void);
        Some(s)
    }
}

/// hivex returns 0-terminated, malloc'd arrays of handles.
fn take_handles(p: *mut usize) -> Vec<usize> {
    let mut out = Vec::new();
    if p.is_null() {
        return out;
    }
    // SAFETY: the array ends with a 0 handle; we free it after copying.
    unsafe {
        let mut i = 0;
        loop {
            let v = *p.add(i);
            if v == 0 {
                break;
            }
            out.push(v);
            i += 1;
        }
        libc::free(p as *mut c_void);
    }
    out
}

fn cstring(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| format!("Registry names cannot contain a NUL character: {s:?}"))
}

impl Hive {
    /// Open a hive file. `write` allows changes (written by `commit`).
    pub fn open(path: &Path, write: bool) -> Result<Hive, String> {
        let lib = lib()?;
        let c = cstring(&path.to_string_lossy())?;
        // SAFETY: valid C string; returns NULL with errno set on failure.
        let h = unsafe { (lib.open)(c.as_ptr(), if write { OPEN_WRITE } else { 0 }) };
        if h.is_null() {
            return Err(errno_text(&format!("Could not open the registry file {}", path.display())));
        }
        Ok(Hive { h, lib, writable: write })
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    pub fn root(&self) -> Node {
        // SAFETY: open handle.
        unsafe { (self.lib.root)(self.h) }
    }

    pub fn name(&self, node: Node) -> String {
        // SAFETY: open handle, node from this hive.
        take_string(unsafe { (self.lib.node_name)(self.h, node) }).unwrap_or_default()
    }

    /// Last write time of a key, as a Windows FILETIME (100 ns since 1601).
    pub fn timestamp(&self, node: Node) -> Option<i64> {
        // SAFETY: open handle, node from this hive.
        let t = unsafe { (self.lib.node_timestamp)(self.h, node) };
        (t > 0).then_some(t)
    }

    pub fn children(&self, node: Node) -> Vec<Node> {
        // SAFETY: open handle, node from this hive.
        take_handles(unsafe { (self.lib.node_children)(self.h, node) })
    }

    /// A direct subkey by name (case-insensitive).
    pub fn child(&self, node: Node, name: &str) -> Option<Node> {
        let c = cstring(name).ok()?;
        // SAFETY: open handle; returns 0 when absent.
        let n = unsafe { (self.lib.node_get_child)(self.h, node, c.as_ptr()) };
        (n != 0).then_some(n)
    }

    /// A key by backslash-separated path from the root ("" is the root).
    pub fn find(&self, path: &str) -> Option<Node> {
        let mut n = self.root();
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            n = self.child(n, part)?;
        }
        Some(n)
    }

    pub fn subkey_names(&self, node: Node) -> Vec<String> {
        self.children(node).into_iter().map(|c| self.name(c)).collect()
    }

    fn value_of(&self, v: ValueH) -> Option<RawValue> {
        // SAFETY: open handle, value handle from this hive; data is malloc'd.
        let name = take_string(unsafe { (self.lib.value_key)(self.h, v) })?;
        let mut t: c_int = 0;
        let mut len: usize = 0;
        let p = unsafe { (self.lib.value_value)(self.h, v, &mut t, &mut len) };
        if p.is_null() {
            return None;
        }
        let data = unsafe {
            let d = std::slice::from_raw_parts(p as *const u8, len).to_vec();
            libc::free(p as *mut c_void);
            d
        };
        Some(RawValue { name, kind: t as u32, data })
    }

    /// Every value of a key ("" is the default value).
    pub fn values(&self, node: Node) -> Vec<RawValue> {
        // SAFETY: open handle, node from this hive.
        take_handles(unsafe { (self.lib.node_values)(self.h, node) })
            .into_iter()
            .filter_map(|v| self.value_of(v))
            .collect()
    }

    /// One value by name (case-insensitive; "" is the default value).
    pub fn value(&self, node: Node, name: &str) -> Option<RawValue> {
        let c = cstring(name).ok()?;
        // SAFETY: open handle; returns 0 when absent.
        let v = unsafe { (self.lib.node_get_value)(self.h, node, c.as_ptr()) };
        if v == 0 {
            return None;
        }
        self.value_of(v)
    }

    fn need_write(&self) -> Result<(), String> {
        if self.writable {
            Ok(())
        } else {
            Err("This registry file is open read-only.".into())
        }
    }

    /// Create a subkey (or return the existing one).
    pub fn add_child(&mut self, parent: Node, name: &str) -> Result<Node, String> {
        self.need_write()?;
        if let Some(n) = self.child(parent, name) {
            return Ok(n);
        }
        let c = cstring(name)?;
        // SAFETY: open writable handle.
        let n = unsafe { (self.lib.node_add_child)(self.h, parent, c.as_ptr()) };
        if n == 0 {
            return Err(errno_text(&format!("Could not create key {name}")));
        }
        Ok(n)
    }

    /// Create every missing key along `path`.
    pub fn create_path(&mut self, path: &str) -> Result<Node, String> {
        let mut n = self.root();
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            n = self.add_child(n, part)?;
        }
        Ok(n)
    }

    /// Delete a key and everything under it.
    pub fn delete_key(&mut self, node: Node) -> Result<(), String> {
        self.need_write()?;
        if node == self.root() {
            return Err("The root key of a registry file cannot be deleted.".into());
        }
        // SAFETY: open writable handle.
        if unsafe { (self.lib.node_delete_child)(self.h, node) } != 0 {
            return Err(errno_text("Could not delete the key"));
        }
        Ok(())
    }

    /// Set (add or replace) one value.
    pub fn set_value(&mut self, node: Node, v: &RawValue) -> Result<(), String> {
        self.need_write()?;
        let key = cstring(&v.name)?;
        let mut data = v.data.clone();
        let sv = SetValue { key: key.as_ptr() as *mut c_char, t: v.kind as c_int, len: data.len(), value: data.as_mut_ptr() as *mut c_char };
        // SAFETY: open writable handle; hivex copies key and data.
        if unsafe { (self.lib.node_set_value)(self.h, node, &sv, 0) } != 0 {
            return Err(errno_text(&format!("Could not write value {}", v.name)));
        }
        Ok(())
    }

    /// Replace all values of a key with `values`.
    pub fn set_values(&mut self, node: Node, values: &[RawValue]) -> Result<(), String> {
        self.need_write()?;
        let keys: Vec<CString> = values.iter().map(|v| cstring(&v.name)).collect::<Result<_, _>>()?;
        let mut datas: Vec<Vec<u8>> = values.iter().map(|v| v.data.clone()).collect();
        let svs: Vec<SetValue> = values
            .iter()
            .zip(keys.iter())
            .zip(datas.iter_mut())
            .map(|((v, k), d)| SetValue { key: k.as_ptr() as *mut c_char, t: v.kind as c_int, len: d.len(), value: d.as_mut_ptr() as *mut c_char })
            .collect();
        // SAFETY: open writable handle; arrays stay alive for the call.
        if unsafe { (self.lib.node_set_values)(self.h, node, svs.len(), svs.as_ptr(), 0) } != 0 {
            return Err(errno_text("Could not write the key's values"));
        }
        Ok(())
    }

    /// Delete one value. Returns false if it did not exist.
    pub fn delete_value(&mut self, node: Node, name: &str) -> Result<bool, String> {
        self.need_write()?;
        let all = self.values(node);
        let keep: Vec<RawValue> = all.iter().filter(|v| !v.name.eq_ignore_ascii_case(name)).cloned().collect();
        if keep.len() == all.len() {
            return Ok(false);
        }
        self.set_values(node, &keep)?;
        Ok(true)
    }

    /// Write the changes back to the hive file.
    pub fn commit(&mut self) -> Result<(), String> {
        self.need_write()?;
        // SAFETY: open writable handle; NULL filename = the file it was opened from.
        if unsafe { (self.lib.commit)(self.h, std::ptr::null(), 0) } != 0 {
            return Err(errno_text("Could not save the registry file"));
        }
        Ok(())
    }
}

impl Drop for Hive {
    fn drop(&mut self) {
        // SAFETY: handle opened by hivex_open, closed once. Uncommitted changes are discarded.
        unsafe {
            (self.lib.close)(self.h);
        }
    }
}

// --- Value encodings -------------------------------------------------------------------

/// REG_SZ / REG_EXPAND_SZ text (UTF-16LE, trailing NULs dropped).
pub fn utf16_text(data: &[u8]) -> String {
    let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// REG_MULTI_SZ strings.
pub fn utf16_multi(data: &[u8]) -> Vec<String> {
    let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    units.split(|&u| u == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// Text as REG_SZ bytes (NUL-terminated UTF-16LE).
pub fn utf16_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect()
}

/// Strings as REG_MULTI_SZ bytes.
pub fn multi_bytes(items: &[String]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for s in items {
        out.extend(utf16_bytes(s));
    }
    out.extend([0, 0]);
    out
}

impl RawValue {
    pub fn string(name: &str, kind: u32, s: &str) -> RawValue {
        RawValue { name: name.into(), kind, data: utf16_bytes(s) }
    }
    pub fn dword(name: &str, v: u32) -> RawValue {
        RawValue { name: name.into(), kind: reg::DWORD, data: v.to_le_bytes().to_vec() }
    }
    pub fn qword(name: &str, v: u64) -> RawValue {
        RawValue { name: name.into(), kind: reg::QWORD, data: v.to_le_bytes().to_vec() }
    }
    /// The value as text, when it is a string type.
    pub fn as_string(&self) -> Option<String> {
        matches!(self.kind, reg::SZ | reg::EXPAND_SZ | reg::LINK).then(|| utf16_text(&self.data))
    }
    /// The value as a number, when it is a DWORD or QWORD.
    pub fn as_number(&self) -> Option<u64> {
        match self.kind {
            reg::DWORD if self.data.len() >= 4 => Some(u32::from_le_bytes(self.data[..4].try_into().ok()?) as u64),
            reg::DWORD_BE if self.data.len() >= 4 => Some(u32::from_be_bytes(self.data[..4].try_into().ok()?) as u64),
            reg::QWORD if self.data.len() >= 8 => Some(u64::from_le_bytes(self.data[..8].try_into().ok()?)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A writable copy of hivex's "minimal" test hive (a root key only).
    pub fn scratch() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("hive");
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hivex-minimal.hive"), &p).unwrap();
        (dir, p)
    }

    #[test]
    fn write_commit_reopen_and_read() {
        if !crate::offline::hivex_for_tests() {
            eprintln!("libhivex not installed; skipping");
            return;
        }
        let (_d, p) = scratch();
        {
            let mut h = Hive::open(&p, true).unwrap();
            let k = h.create_path(r"Software\Microsoft\Windows\CurrentVersion\Run").unwrap();
            h.set_value(k, &RawValue::string("Old App", reg::SZ, r"C:\Gone\old.exe /quiet")).unwrap();
            h.set_value(k, &RawValue::dword("Number", 42)).unwrap();
            h.set_value(k, &RawValue::string("", reg::SZ, "default")).unwrap();
            h.commit().unwrap();
        }
        let h = Hive::open(&p, false).unwrap();
        // Case-insensitive lookups, as on Windows.
        let k = h.find(r"SOFTWARE\microsoft\WINDOWS\CurrentVersion\run").expect("key");
        assert_eq!(h.value(k, "old app").unwrap().as_string().unwrap(), r"C:\Gone\old.exe /quiet");
        assert_eq!(h.value(k, "Number").unwrap().as_number(), Some(42));
        assert_eq!(h.value(k, "").unwrap().as_string().unwrap(), "default");
        assert_eq!(h.values(k).len(), 3);
        assert!(h.timestamp(k).is_some());
        drop(h);

        let mut h = Hive::open(&p, true).unwrap();
        let k = h.find(r"Software\Microsoft\Windows\CurrentVersion\Run").unwrap();
        assert!(h.delete_value(k, "OLD APP").unwrap());
        assert!(!h.delete_value(k, "missing").unwrap());
        let cv = h.find(r"Software\Microsoft\Windows\CurrentVersion").unwrap();
        let run = h.child(cv, "Run").unwrap();
        h.delete_key(run).unwrap();
        h.commit().unwrap();
        drop(h);
        let h = Hive::open(&p, false).unwrap();
        assert!(h.find(r"Software\Microsoft\Windows\CurrentVersion").is_some());
        assert!(h.find(r"Software\Microsoft\Windows\CurrentVersion\Run").is_none());
    }

    #[test]
    fn read_only_refuses_writes() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let (_d, p) = scratch();
        let mut h = Hive::open(&p, false).unwrap();
        let r = h.root();
        assert!(h.add_child(r, "X").is_err());
    }

    #[test]
    fn encodings_round_trip() {
        assert_eq!(utf16_text(&utf16_bytes("Grüße ™")), "Grüße ™");
        let m = vec!["a".to_string(), "bc".to_string()];
        assert_eq!(utf16_multi(&multi_bytes(&m)), m);
        assert_eq!(RawValue::qword("q", 1 << 40).as_number(), Some(1 << 40));
    }
}
