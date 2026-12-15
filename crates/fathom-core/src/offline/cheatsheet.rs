//! The Terminal page's cheat sheet (cheatsheet.json, shared with the app's
//! side panel) and the boot test of its commands: every command shown runs
//! on the real image, against the made-up Windows of the test VM, through
//! the Terminal's own root shell. A command that cannot work on the stick
//! fails the boot test instead of failing for you.

use serde::Deserialize;

/// The file the app's panel shows.
pub const JSON: &str = include_str!("cheatsheet.json");

#[derive(Debug, Deserialize)]
pub struct Sheet {
    pub sections: Vec<Section>,
    #[serde(default)]
    pub tips: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub note: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Deserialize)]
pub struct Item {
    /// Shown and typed; {WORD} marks a placeholder.
    pub cmd: String,
    pub what: String,
    /// The concrete command the boot test runs (default: cmd).
    #[serde(default, rename = "try")]
    pub try_cmd: Option<String>,
    /// Interactive program: the test only checks it is installed.
    #[serde(default)]
    pub exists: Option<String>,
}

pub fn sheet() -> Sheet {
    serde_json::from_str(JSON).expect("cheatsheet.json is valid (checked by tests)")
}

/// True when the command still has a {PLACEHOLDER} in it.
fn has_placeholder(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            let mut j = i + 1;
            while j < b.len() && (b[j].is_ascii_uppercase() || b[j] == b'_') {
                j += 1;
            }
            if j > i + 1 && j < b.len() && b[j] == b'}' {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// One command the test runs: what the panel shows, and the bash to run.
pub struct Check {
    pub label: String,
    pub bash: String,
}

/// Every check, in panel order, plus the "Your drives" one-click cd.
pub fn checks() -> Result<Vec<Check>, String> {
    let s: Sheet = serde_json::from_str(JSON).map_err(|e| format!("cheatsheet.json: {e}"))?;
    let mut out = vec![Check { label: "Your drives: cd into an open partition".into(), bash: "cd \"$WIN\" && ls >/dev/null".into() }];
    for sec in &s.sections {
        for it in &sec.items {
            let bash = match (&it.exists, &it.try_cmd) {
                (Some(prog), _) => format!("command -v {prog}"),
                (None, Some(t)) => t.clone(),
                (None, None) if has_placeholder(&it.cmd) => return Err(format!("\"{}\" has a placeholder but no \"try\"", it.cmd)),
                (None, None) => it.cmd.clone(),
            };
            out.push(Check { label: format!("{}: {}", sec.title, it.cmd), bash });
        }
    }
    Ok(out)
}

/// A bash script that runs every check from `$WIN/Users/Sam` and prints one
/// line per check: `@@cs <index> <exit code> <first error text>`.
/// win: Windows opened with changes allowed; hib: hibernated Windows opened
/// read-only; data: FATHOM-DATA. Leaves nothing behind on FATHOM-DATA.
pub fn script(checks: &[Check], win: &str, hib: &str, data: &str) -> String {
    let q = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
    let mut s = String::from("#!/bin/bash\n# Generated from cheatsheet.json by fathom-core (boot test).\nset +e\n");
    s += &format!("export WIN={} HIB={} DATA={}\n", q(win), q(hib), q(data));
    s += "ERR=$(mktemp)\nrm -rf \"$DATA/cheatsheet-test\"\nmkdir -p \"$DATA/cheatsheet-test\"\n";
    for (i, c) in checks.iter().enumerate() {
        s += &format!("cd \"$WIN/Users/Sam\" && ( {} ) </dev/null >/dev/null 2>\"$ERR\"; echo \"@@cs {i} $? $(head -c 300 \"$ERR\" | tr '\\n\\r' '  ')\"\n", c.bash);
    }
    s += "rm -rf \"$DATA/cheatsheet-test\" \"$ERR\"\n";
    s
}

/// Failures from the script's output: (label, exit code, error text).
/// A check with no result line counts as failed.
pub fn failures(checks: &[Check], output: &str) -> Vec<(String, String, String)> {
    let mut seen = vec![None; checks.len()];
    for line in output.lines() {
        let Some(rest) = line.trim_start().strip_prefix("@@cs ") else { continue };
        let mut p = rest.splitn(3, ' ');
        let (Some(i), Some(rc)) = (p.next().and_then(|x| x.parse::<usize>().ok()), p.next()) else { continue };
        if i < seen.len() {
            seen[i] = Some((rc.to_string(), p.next().unwrap_or("").trim().to_string()));
        }
    }
    checks
        .iter()
        .zip(seen)
        .filter_map(|(c, r)| match r {
            Some((rc, _)) if rc == "0" => None,
            Some((rc, err)) => Some((c.label.clone(), rc, err)),
            None => Some((c.label.clone(), "none".into(), "no result".into())),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_parses_and_every_placeholder_has_a_try() {
        let s = sheet();
        assert!(!s.sections.is_empty());
        let c = checks().unwrap();
        assert_eq!(c.len(), 1 + s.sections.iter().map(|x| x.items.len()).sum::<usize>());
        assert!(has_placeholder("cp {FILE} x") && !has_placeholder("find . -exec cp {} x \\;"));
    }

    /// Runs the real commands on this machine against the made-up user's
    /// files. CI installs the image's tools and sets FATHOM_REQUIRE_TOOLS=1;
    /// a dev box without them skips instead of failing.
    #[cfg(unix)]
    #[test]
    fn commands_run_against_made_up_files() {
        let tools = ["rsync", "tree", "ncdu", "nano", "unzip", "file"];
        let have = |t: &str| std::process::Command::new("bash").args(["-c", &format!("command -v {t}")]).output().is_ok_and(|o| o.status.success());
        let lacking: Vec<_> = tools.iter().filter(|t| !have(t)).collect();
        if !lacking.is_empty() {
            assert!(std::env::var("FATHOM_REQUIRE_TOOLS").as_deref() != Ok("1"), "missing tools: {lacking:?}");
            eprintln!("skipped: this machine lacks {lacking:?}");
            return;
        }
        // FATHOM_CS_DIR: run on a given folder (e.g. a mounted NTFS volume).
        let base = std::env::var_os("FATHOM_CS_DIR").map(std::path::PathBuf::from).unwrap_or(std::env::temp_dir()).join(format!("fathom-cs-{}", std::process::id()));
        let (win, hib, data) = (base.join("win"), base.join("hib"), base.join("data"));
        for d in [&win, &hib] {
            super::super::fake::user_files(d).unwrap();
            std::fs::create_dir_all(d.join("Program Files")).unwrap();
        }
        std::fs::create_dir_all(&data).unwrap();
        let c = checks().unwrap();
        let sc = script(&c, win.to_str().unwrap(), hib.to_str().unwrap(), data.to_str().unwrap());
        let out = std::process::Command::new("bash").arg("-c").arg(&sc).output().unwrap();
        let left = data.join("cheatsheet-test").exists();
        let _ = std::fs::remove_dir_all(&base);
        // The drives Fathom opened exist only on the stick (the boot test runs this there).
        let on_stick = std::path::Path::new("/run/fathom-drives").exists();
        let bad: Vec<_> = failures(&c, &String::from_utf8_lossy(&out.stdout)).into_iter().filter(|(l, _, _)| on_stick || !l.contains("/run/fathom-drives")).collect();
        assert!(bad.is_empty(), "failed: {bad:#?}");
        assert!(!left, "the test folder on FATHOM-DATA was not removed");
    }
}
