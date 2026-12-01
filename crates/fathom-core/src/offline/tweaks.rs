//! Hivewright's tweaks, applied to an offline Windows.
//!
//! `tweaks.json` is Hivewright's catalog, copied unchanged from the commit
//! Fathom's CI builds Hivewright.exe from (CI checks they match). Each tweak
//! is a list of registry operations to turn it on, off, or (for value
//! tweaks) to apply and reset. Machine-wide operations (HKLM, HKU\.DEFAULT)
//! run once; per-user operations (HKCU) run for each user chosen.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::hivex::{reg, RawValue};
use super::journal::ChangeSet;
use super::windows::{RegLoc, Registry, Root, WinInfo};

#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct TweakOp {
    pub root: String,
    pub path: String,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: Option<String>,
    pub view: Option<String>,
    pub delete: bool,
    pub delete_key: bool,
    pub delete_if_empty: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(default)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct TweakVariable {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[ts(type = "number")]
    pub min: i64,
    #[ts(type = "number")]
    pub max: i64,
    pub default: String,
    pub unit: Option<String>,
    pub hint: Option<String>,
    /// The typed number is multiplied by this before it is written.
    #[ts(type = "number")]
    pub scale: i64,
}

impl Default for TweakVariable {
    fn default() -> Self {
        TweakVariable { id: String::new(), label: String::new(), kind: "int".into(), min: 0, max: i64::MAX, default: String::new(), unit: None, hint: None, scale: 1 }
    }
}

impl TweakVariable {
    fn is_int(&self) -> bool {
        self.kind == "int"
    }
    fn to_stored(&self, input: &str) -> String {
        match (self.is_int() && self.scale > 1, input.trim().parse::<i64>()) {
            (true, Ok(n)) => (n * self.scale).to_string(),
            _ => input.trim().to_string(),
        }
    }
    fn shown(&self, stored: u64) -> String {
        if self.scale > 1 && stored.is_multiple_of(self.scale as u64) {
            (stored / self.scale as u64).to_string()
        } else {
            stored.to_string()
        }
    }
    pub fn validate(&self, input: &str) -> Result<(), String> {
        if self.is_int() {
            let n: i64 = input.trim().parse().map_err(|_| format!("{} must be a whole number.", self.label))?;
            if n < self.min || n > self.max {
                return Err(format!("{} must be between {} and {}{}.", self.label, self.min, self.max, self.unit.as_ref().map(|u| format!(" {u}")).unwrap_or_default()));
            }
            Ok(())
        } else if input.chars().count() as i64 > self.max {
            Err(format!("{} can be at most {} characters.", self.label, self.max))
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Tweak {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// "toggle" or "value".
    pub kind: String,
    /// none | explorer | signout | restart (when Windows is running).
    pub restart: String,
    pub min_build: u32,
    pub max_build: u32,
    pub skip_builds: Option<Vec<u32>>,
    pub min_edition: Option<String>,
    /// low | medium | high.
    pub risk: String,
    pub common: bool,
    pub details: Option<String>,
    pub source: Option<String>,
    pub confirm: Option<String>,
    pub on: Vec<TweakOp>,
    pub off: Vec<TweakOp>,
    pub variables: Vec<TweakVariable>,
    pub apply: Vec<TweakOp>,
    pub reset: Vec<TweakOp>,
}

impl Tweak {
    fn all_ops(&self) -> impl Iterator<Item = &TweakOp> {
        self.on.iter().chain(&self.off).chain(&self.apply).chain(&self.reset)
    }
    pub fn touches_user(&self) -> bool {
        self.all_ops().any(|o| o.root.eq_ignore_ascii_case("HKCU"))
    }
    pub fn touches_machine(&self) -> bool {
        self.all_ops().any(|o| !o.root.eq_ignore_ascii_case("HKCU"))
    }
    /// The warning to confirm before turning it on (high risk always has one).
    pub fn confirm_text(&self) -> Option<String> {
        self.confirm.clone().or_else(|| {
            (self.risk == "high").then(|| format!("\"{}\" is marked high risk: it can weaken security or stop some software or devices from working. Every change is backed up and can be undone from the Undo Center.", self.name))
        })
    }
    pub fn supported(&self, win: &WinInfo) -> bool {
        let b = win.build;
        let skip = matches!(&self.skip_builds, Some(s) if s.len() == 2 && b >= s[0] && b <= s[1]);
        let tier = match self.min_edition.as_deref() {
            Some("pro") => 1,
            Some("enterprise") => 2,
            _ => 0,
        };
        b >= self.min_build && (self.max_build == 0 || b <= self.max_build) && !skip && edition_tier(&win.edition_id) >= tier
    }
}

/// 0 = Home, 1 = Pro, 2 = Enterprise or Education (Hivewright's WinVersion.TierOf).
pub fn edition_tier(edition_id: &str) -> u8 {
    let e = edition_id.to_lowercase();
    if e.starts_with("enterprise") || e.starts_with("iotenterprise") || e == "education" || e == "server" || e.starts_with("serverstandard") || e.starts_with("serverdatacenter") {
        2
    } else if e.starts_with("professional") || e.starts_with("pro") {
        1
    } else {
        0
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    tweaks: Vec<Tweak>,
    category_order: Vec<String>,
}

/// The catalog and its category order.
pub fn catalog() -> (Vec<Tweak>, Vec<String>) {
    let c: Catalog = serde_json::from_str(include_str!("tweaks.json")).expect("tweaks.json");
    (c.tweaks, c.category_order)
}

/// What the UI shows for one tweak on one Windows (and one user).
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct TweakView {
    pub tweak: Tweak,
    pub supported: bool,
    /// Pro, Enterprise and Education only…
    pub edition_note: Option<String>,
    pub confirm_text: Option<String>,
    pub touches_user: bool,
    pub touches_machine: bool,
    /// Toggle: on now (for the user given, where it is per-user).
    pub on: Option<bool>,
    /// Value tweak: current values (or defaults).
    pub values: BTreeMap<String, String>,
}

fn loc_of(op: &TweakOp) -> Result<RegLoc, String> {
    let root = match op.root.to_ascii_uppercase().as_str() {
        "HKLM" => Root::HKLM,
        "HKCU" => Root::HKCU,
        "HKU" => Root::HKU,
        r => return Err(format!("Unknown registry root {r}")),
    };
    let mut l = RegLoc::new(root, &op.path);
    if op.view.as_deref() == Some("32") {
        l = l.view32();
    }
    Ok(l)
}

fn parse_number(t: &str) -> Result<u64, String> {
    let t = t.trim();
    let r = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16),
        None => t.parse(),
    };
    r.map_err(|_| format!("{t:?} is not a number"))
}

/// The registry value a tweak operation writes.
pub fn encode(op: &TweakOp, text: &str) -> Result<RawValue, String> {
    let name = op.name.clone().unwrap_or_default();
    Ok(match op.kind.as_str() {
        "dword" => RawValue::dword(&name, u32::try_from(parse_number(text)?).map_err(|_| format!("{text} does not fit a DWORD"))?),
        "qword" => RawValue::qword(&name, parse_number(text)?),
        "expand" => RawValue::string(&name, reg::EXPAND_SZ, text),
        "multi" => RawValue { name, kind: reg::MULTI_SZ, data: super::hivex::multi_bytes(&text.split('|').map(String::from).collect::<Vec<_>>()) },
        _ => RawValue::string(&name, reg::SZ, text),
    })
}

fn matches(reg: &mut Registry, op: &TweakOp, user: Option<&str>) -> bool {
    let Ok(loc) = loc_of(op) else { return false };
    if op.delete_key {
        return !reg.exists(&loc, user);
    }
    let current = reg.value(&loc, op.name.as_deref().unwrap_or(""), user);
    if op.delete {
        return current.is_none();
    }
    let (Some(cur), Ok(want)) = (current, encode(op, op.value.as_deref().unwrap_or(""))) else { return false };
    match (want.as_number(), cur.as_number(), want.as_string(), cur.as_string()) {
        (Some(a), Some(b), _, _) => a == b,
        (_, _, Some(a), Some(b)) => a == b,
        _ => want.kind == cur.kind && want.data == cur.data,
    }
}

/// Every tweak with its state. `user` (SID) decides per-user state; without
/// one, per-user tweaks show no state.
pub fn view(reg: &mut Registry, user: Option<&str>) -> Vec<TweakView> {
    let (tweaks, _) = catalog();
    tweaks
        .into_iter()
        .map(|t| {
            let needs_user = t.touches_user();
            let can_read = !needs_user || user.is_some();
            let on = (t.kind == "toggle" && can_read && !t.on.is_empty()).then(|| t.on.iter().all(|op| matches(reg, op, user)));
            let mut values: BTreeMap<String, String> = t.variables.iter().map(|v| (v.id.clone(), v.default.clone())).collect();
            if can_read {
                for op in &t.apply {
                    let Some(id) = op.value.as_deref().and_then(|v| v.strip_prefix('{')).and_then(|v| v.strip_suffix('}')) else { continue };
                    let Ok(loc) = loc_of(op) else { continue };
                    let Some(raw) = reg.value(&loc, op.name.as_deref().unwrap_or(""), user) else { continue };
                    let var = t.variables.iter().find(|v| v.id == id);
                    let shown = if let Some(n) = raw.as_number() {
                        var.map(|v| v.shown(n)).unwrap_or_else(|| n.to_string())
                    } else if let Some(s) = raw.as_string() {
                        match (var, s.trim().parse::<u64>()) {
                            (Some(v), Ok(n)) if v.is_int() => v.shown(n),
                            _ => s,
                        }
                    } else {
                        continue;
                    };
                    values.insert(id.to_string(), shown);
                }
            }
            TweakView {
                supported: t.supported(&reg.win.info),
                edition_note: match t.min_edition.as_deref() {
                    Some("pro") => Some("Pro, Enterprise and Education only".into()),
                    Some("enterprise") => Some("Enterprise and Education only".into()),
                    _ => None,
                },
                confirm_text: t.confirm_text(),
                touches_user: needs_user,
                touches_machine: t.touches_machine(),
                on,
                values,
                tweak: t,
            }
        })
        .collect()
}

/// What to do with a tweak.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum TweakAction {
    On,
    Off,
    /// Value tweak: write these values (variable id → text typed).
    Apply(BTreeMap<String, String>),
    /// Value tweak: back to Windows' default.
    Reset,
}

/// Apply one tweak in a backed-up session. Per-user operations run for each
/// SID in `users`; machine operations once.
pub fn apply(reg: &mut Registry, data: &std::path::Path, uuid: &str, id: &str, action: &TweakAction, users: &[String]) -> Result<Option<String>, String> {
    let (tweaks, _) = catalog();
    let t = tweaks.into_iter().find(|t| t.id == id).ok_or("Unknown tweak.")?;
    if !t.supported(&reg.win.info) {
        return Err(format!("\"{}\" does not apply to this Windows.", t.name));
    }
    if t.touches_user() && users.is_empty() {
        return Err("Choose which users this applies to.".into());
    }
    let (ops, vars): (&[TweakOp], Option<BTreeMap<String, String>>) = match action {
        TweakAction::On => (&t.on, None),
        TweakAction::Off => (&t.off, None),
        TweakAction::Reset => (&t.reset, None),
        TweakAction::Apply(values) => {
            for v in &t.variables {
                v.validate(values.get(&v.id).map(String::as_str).unwrap_or(""))?;
            }
            (&t.apply, Some(t.variables.iter().map(|v| (v.id.clone(), v.to_stored(values.get(&v.id).map(String::as_str).unwrap_or("")))).collect()))
        }
    };
    let verb = match action {
        TweakAction::On => "on",
        TweakAction::Off => "off",
        TweakAction::Apply(_) => "set",
        TweakAction::Reset => "reset",
    };
    let label = format!("Tweak: {} ({verb})", t.name);
    let mut cs = ChangeSet::begin(reg, data, &label, uuid)?;
    for op in ops {
        let loc = loc_of(op)?;
        let targets: Vec<Option<&str>> = if loc.root == Root::HKCU { users.iter().map(|s| Some(s.as_str())).collect() } else { vec![None] };
        for user in targets {
            run_op(&mut cs, op, &loc, user, vars.as_ref(), &t.name)?;
        }
    }
    cs.finish()
}

fn run_op(cs: &mut ChangeSet, op: &TweakOp, loc: &RegLoc, user: Option<&str>, vars: Option<&BTreeMap<String, String>>, label: &str) -> Result<(), String> {
    if op.delete_key {
        cs.delete_key(loc, user, label)?;
        return Ok(());
    }
    let name = op.name.clone().unwrap_or_default();
    if op.delete {
        cs.delete_value(loc, user, &name, label)?;
        return Ok(());
    }
    let mut text = op.value.clone().unwrap_or_default();
    if let Some(vars) = vars {
        for (k, v) in vars {
            text = text.replace(&format!("{{{k}}}"), v.trim());
        }
    }
    if op.delete_if_empty && text.trim().is_empty() {
        cs.delete_value(loc, user, &name, label)?;
        return Ok(());
    }
    cs.set_value(loc, user, encode(op, &text)?, label)
}

#[cfg(test)]
mod tests {
    use super::super::windows::testwin::{fake, SID, SID2};
    use super::super::windows::Windows;
    use super::*;

    #[test]
    fn catalog_loads_and_is_well_formed() {
        let (tweaks, order) = catalog();
        assert!(tweaks.len() >= 150, "{}", tweaks.len());
        assert!(!order.is_empty());
        for t in &tweaks {
            assert!(order.contains(&t.category), "{}: category {}", t.id, t.category);
            for op in t.all_ops() {
                loc_of(op).unwrap();
                if !op.delete && !op.delete_key {
                    let v = op.value.clone().unwrap_or_default();
                    if !v.contains('{') {
                        encode(op, &v).unwrap_or_else(|e| panic!("{}: {e}", t.id));
                    }
                }
            }
            if t.kind == "toggle" {
                assert!(!t.on.is_empty(), "{} has no on ops", t.id);
            }
        }
    }

    #[test]
    fn toggles_per_user_and_machine_with_undo() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let data = tempfile::tempdir().unwrap();
        let w = Windows::open(f.root()).unwrap();
        // A per-user toggle: Sam only.
        let mut reg = Registry::new(&w, true);
        assert_eq!(view(&mut reg, Some(SID)).iter().find(|v| v.tweak.id == "show-extensions").unwrap().on, Some(false));
        let id = apply(&mut reg, data.path(), "U", "show-extensions", &TweakAction::On, &[SID.to_string()]).unwrap().unwrap();
        assert_eq!(view(&mut reg, Some(SID)).iter().find(|v| v.tweak.id == "show-extensions").unwrap().on, Some(true));
        assert_eq!(view(&mut reg, Some(SID2)).iter().find(|v| v.tweak.id == "show-extensions").unwrap().on, Some(false));
        // Needs users.
        assert!(apply(&mut reg, data.path(), "U", "show-extensions", &TweakAction::On, &[]).is_err());
        // Undo puts it back.
        crate::offline::journal::undo(&mut reg, data.path(), &id, None, "U").unwrap();
        assert_eq!(view(&mut reg, Some(SID)).iter().find(|v| v.tweak.id == "show-extensions").unwrap().on, Some(false));

        // A machine-only toggle that the fake Windows supports.
        let (tweaks, _) = catalog();
        let m = tweaks.iter().find(|t| t.kind == "toggle" && !t.touches_user() && t.supported(&w.info) && t.on.iter().all(|o| !o.delete_key)).unwrap();
        apply(&mut reg, data.path(), "U", &m.id, &TweakAction::On, &[]).unwrap();
        assert_eq!(view(&mut reg, None).iter().find(|v| v.tweak.id == m.id).unwrap().on, Some(true), "{}", m.id);
        apply(&mut reg, data.path(), "U", &m.id, &TweakAction::Off, &[]).unwrap();
        assert_eq!(view(&mut reg, None).iter().find(|v| v.tweak.id == m.id).unwrap().on, Some(false), "{}", m.id);
    }

    #[test]
    fn value_tweaks_validate_scale_and_read_back() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let data = tempfile::tempdir().unwrap();
        let w = Windows::open(f.root()).unwrap();
        let mut reg = Registry::new(&w, true);
        let (tweaks, _) = catalog();
        let t = tweaks.iter().find(|t| t.kind == "value" && t.supported(&w.info) && t.variables.iter().all(|v| v.is_int()) && t.variables.len() == 1).unwrap();
        let v = &t.variables[0];
        let users = vec![SID.to_string()];
        // Out of range is refused.
        if v.max < i64::MAX {
            let bad = BTreeMap::from([(v.id.clone(), (v.max + 1).to_string())]);
            assert!(apply(&mut reg, data.path(), "U", &t.id, &TweakAction::Apply(bad), &users).is_err());
        }
        let good = v.min.max(1).min(v.max).to_string();
        apply(&mut reg, data.path(), "U", &t.id, &TweakAction::Apply(BTreeMap::from([(v.id.clone(), good.clone())])), &users).unwrap();
        let shown = view(&mut reg, Some(SID)).into_iter().find(|x| x.tweak.id == t.id).unwrap();
        assert_eq!(shown.values[&v.id], good, "{}", t.id);
    }

    #[test]
    fn edition_tiers() {
        assert_eq!(edition_tier("Core"), 0);
        assert_eq!(edition_tier("Professional"), 1);
        assert_eq!(edition_tier("Enterprise"), 2);
        assert_eq!(edition_tier("Education"), 2);
    }
}
