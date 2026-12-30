//! Friendly names for ALSA devices, built from the kernel and udev records.

use std::path::Path;

use crate::i18n::tr;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardInfo {
    pub driver: String,
    pub card: String,
    pub device: String,
    pub vendor: String,
    pub model: String,
    pub bus: String,
    pub form_factor: String,
}

/// Split `plughw:CARD=PCH,DEV=2` into the card and device.
pub fn parse_id(id: &str) -> Option<(&str, u32)> {
    let rest = id.split_once(':')?.1;
    let (mut card, mut dev) = (None, 0);
    for (i, part) in rest.split(',').enumerate() {
        match part.split_once('=') {
            Some(("CARD", v)) => card = Some(v),
            Some(("DEV", v)) => dev = v.parse().ok()?,
            None if i == 0 => card = Some(part),
            None if i == 1 => dev = part.parse().ok()?,
            _ => {}
        }
    }
    let card = card.filter(|c| !c.is_empty() && !c.contains(['/', '.']))?;
    Some((card, dev))
}

/// Find a card's driver and name in `/proc/asound/cards`.
pub fn parse_cards(text: &str, card: &str) -> Option<(u32, String, String)> {
    text.lines().find_map(|line| {
        let (index, rest) = line.split_once('[')?;
        let (id, rest) = rest.split_once(']')?;
        let index: u32 = index.trim().parse().ok()?;
        if id.trim() != card && index.to_string() != card {
            return None;
        }
        let (driver, name) = rest.trim_start_matches(':').split_once(" - ")?;
        Some((index, driver.trim().to_string(), name.trim().to_string()))
    })
}

/// Find a device's name in `/proc/asound/pcm`.
pub fn parse_pcm(text: &str, card: u32, dev: u32) -> Option<String> {
    let key = format!("{card:02}-{dev:02}:");
    let rest = text.lines().find_map(|l| l.strip_prefix(&key))?;
    let mut parts = rest.split(" : ");
    let id = parts.next()?.trim();
    let name = parts.next().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(id);
    Some(name.to_string())
}

fn decode_udev(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'x') && i + 3 < b.len() {
            if let Some(x) = v.get(i + 2..i + 4).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(x);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).trim().to_string()
}

/// Fill in vendor, model and connection from a udev database entry.
pub fn apply_udev(info: &mut CardInfo, text: &str) {
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix("E:")?.strip_prefix(key)?.strip_prefix('='))
            .map(decode_udev)
            .filter(|v| !v.is_empty())
    };
    info.bus = get("ID_BUS").unwrap_or_default();
    info.form_factor = get("SOUND_FORM_FACTOR").unwrap_or_default();
    info.vendor = get("ID_VENDOR_ENC").or_else(|| get("ID_VENDOR_FROM_DATABASE")).unwrap_or_default();
    info.model = get("ID_MODEL_ENC").or_else(|| get("ID_MODEL_FROM_DATABASE")).unwrap_or_default();
}

fn short_vendor(v: &str) -> &str {
    let mut v = v.trim();
    for suffix in [" Corporation", " Corp.", " Corp", " Inc.", " Inc", " Co., Ltd.", " Co.,Ltd", " Ltd.", " Ltd", " GmbH", " ApS", " A/S", " Technology"] {
        v = v.strip_suffix(suffix).unwrap_or(v).trim_end_matches([',', ' ']);
    }
    v
}

/// Build a readable name such as "Built-in Audio · Analog".
pub fn friendly_name(info: &CardInfo) -> String {
    let usb = info.bus == "usb" || info.driver.starts_with("USB");
    let hdmi = info.device.contains("HDMI") || info.device.contains("DisplayPort");
    let vendor = short_vendor(&info.vendor);
    let base = if usb {
        let model = if info.model.is_empty() { info.card.as_str() } else { info.model.as_str() };
        let first = vendor.split_whitespace().next().unwrap_or("");
        if first.is_empty() || model.to_lowercase().contains(&first.to_lowercase()) || vendor.eq_ignore_ascii_case("Generic") {
            model.to_string()
        } else {
            format!("{vendor} {model}")
        }
    } else if hdmi {
        let who = if info.card.contains("NVidia") { "NVIDIA" } else if info.card.contains("ATI") || vendor.contains("AMD") || vendor.contains("Advanced Micro") { "AMD" } else { vendor };
        format!("{who} HDMI").trim().to_string()
    } else if info.form_factor == "internal" || info.driver == "HDA-Intel" {
        tr("Built-in Audio").to_string()
    } else {
        info.card.clone()
    };

    let d = info.device.as_str();
    let kind = if hdmi {
        d.rsplit(' ').next().and_then(|n| n.parse::<u32>().ok()).map(|n| (n + 1).to_string()).unwrap_or_default()
    } else if d.contains("Alt Analog") {
        tr("Analog (alternate)").to_string()
    } else if d.contains("Analog") {
        tr("Analog").to_string()
    } else if d.contains("Digital") || d.contains("IEC958") || d.contains("SPDIF") {
        tr("Digital").to_string()
    } else if d.starts_with("USB Audio") {
        d.strip_prefix("USB Audio").unwrap_or("").trim().to_string()
    } else if d == info.card || base.contains(d) {
        String::new()
    } else {
        d.to_string()
    };
    if kind.is_empty() {
        base
    } else if hdmi {
        format!("{base} {kind}")
    } else {
        format!("{base} · {kind}")
    }
}

/// Look up the friendly name of an ALSA device on this machine.
pub fn lookup(id: &str) -> Option<String> {
    lookup_in(id, Path::new("/proc/asound"), Path::new("/run/udev/data"))
}

pub fn lookup_in(id: &str, proc_dir: &Path, udev_dir: &Path) -> Option<String> {
    let (card, dev) = parse_id(id)?;
    let (index, driver, name) = parse_cards(&std::fs::read_to_string(proc_dir.join("cards")).ok()?, card)?;
    let device = std::fs::read_to_string(proc_dir.join("pcm")).ok().and_then(|t| parse_pcm(&t, index, dev)).unwrap_or_default();
    let mut info = CardInfo { driver, card: name, device, ..Default::default() };
    if let Ok(t) = std::fs::read_to_string(udev_dir.join(format!("+sound:card{index}"))) {
        apply_udev(&mut info, &t);
    }
    Some(friendly_name(&info)).filter(|n| !n.is_empty())
}

/// Kernel entry that exists for as long as the device's card is connected.
pub fn proc_entry(id: &str) -> Option<std::path::PathBuf> {
    let (card, _) = parse_id(id)?;
    let root = Path::new("/proc/asound");
    Some(if card.parse::<u32>().is_ok() { root.join(format!("card{card}")) } else { root.join(card) })
}
