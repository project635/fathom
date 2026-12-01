//! Connected displays from DRM connectors (/sys/class/drm/cardN-<connector>).

use std::collections::HashMap;

use crate::edid;
use crate::model::DisplayInfo;
use crate::root::Root;

const DRM: &str = "/sys/class/drm";

pub fn collect(root: &Root, pnp: &HashMap<String, String>) -> Vec<DisplayInfo> {
    root.list(DRM)
        .into_iter()
        // "card1-HDMI-A-1" (connectors), not "card1" or "renderD128".
        .filter_map(|n| {
            let (card, conn) = n.split_once('-')?;
            card.starts_with("card")
                .then(|| (n.clone(), conn.to_string()))
        })
        .filter(|(dir, _)| {
            root.value(&format!("{DRM}/{dir}/status")).as_deref() == Some("connected")
        })
        .map(|(dir, connector)| display(root, pnp, &dir, connector))
        .collect()
}

fn display(
    root: &Root,
    pnp: &HashMap<String, String>,
    dir: &str,
    connector: String,
) -> DisplayInfo {
    let base = format!("{DRM}/{dir}");
    let mut modes: Vec<String> = root
        .read(&format!("{base}/modes"))
        .map(|m| m.lines().map(str::to_string).collect())
        .unwrap_or_default();
    modes.dedup();

    let mut info = DisplayInfo {
        connection: connection_kind(&connector).to_string(),
        connector,
        modes,
        ..Default::default()
    };

    if let Some(e) = root.read_bytes(&format!("{base}/edid")).ok().and_then(|b| edid::parse(&b)) {
        apply_edid(&mut info, e, pnp);
    }
    info
}

/// Fill a display's identity from its EDID (also used by Fathom for Windows).
pub fn apply_edid(info: &mut DisplayInfo, e: edid::Edid, pnp: &HashMap<String, String>) {
    info.manufacturer = pnp.get(&e.manufacturer_code).cloned();
    info.manufacturer_code = Some(e.manufacturer_code);
    info.product_code = Some(format!("{:04X}", e.product_code));
    info.serial = e.serial_text.or(e.serial_number.map(|n| n.to_string()));
    info.name = e.name;
    info.year = e.year;
    info.edid_version = Some(e.version);
    info.max_refresh_hz = e.max_refresh_hz;
    if let Some((w, h)) = e.size_cm {
        info.size_cm = Some([w, h]);
        let d = ((w * w + h * h) as f64).sqrt() / 2.54;
        info.diagonal_in = Some((d * 10.0).round() / 10.0);
    }
    if let Some((w, h, hz)) = e.native {
        info.native_width = Some(w);
        info.native_height = Some(h);
        info.native_refresh_hz = Some(hz);
    }
}

/// Kernel connector type → plain words. Prefix match, so MST names such as
/// "DP-1-1" still read as DisplayPort.
fn connection_kind(connector: &str) -> &'static str {
    const KINDS: &[(&str, &str)] = &[
        ("eDP", "Built-in screen"),
        ("LVDS", "Built-in screen"),
        ("DSI", "Built-in screen"),
        ("DP", "DisplayPort"),
        ("HDMI", "HDMI"),
        ("DVI", "DVI"),
        ("VGA", "VGA"),
        ("Virtual", "Virtual"),
        ("USB", "USB"),
    ];
    KINDS
        .iter()
        .find(|(prefix, _)| connector.starts_with(prefix))
        .map(|(_, kind)| *kind)
        .unwrap_or("Other")
}

#[cfg(test)]
mod tests {
    use super::connection_kind;

    #[test]
    fn kinds() {
        assert_eq!(connection_kind("DP-1"), "DisplayPort");
        assert_eq!(connection_kind("HDMI-A-2"), "HDMI");
        assert_eq!(connection_kind("eDP-1"), "Built-in screen");
        assert_eq!(connection_kind("Virtual-1"), "Virtual");
        assert_eq!(connection_kind("DP-1-1"), "DisplayPort");
    }
}
