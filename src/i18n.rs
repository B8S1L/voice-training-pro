//! Interface translations. English text doubles as the lookup key.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

#[path = "i18n_table.rs"]
mod table;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    En,
    Es,
    Fr,
    De,
    Pt,
}

impl Lang {
    pub const ALL: [Lang; 5] = [Lang::En, Lang::Es, Lang::Fr, Lang::De, Lang::Pt];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Pt => "pt",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::Pt => "Português",
        }
    }

    /// Match a language code or locale such as `es_MX.UTF-8`.
    pub fn from_code(code: &str) -> Option<Lang> {
        let prefix = code.get(..2)?.to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == prefix)
    }

    /// The operating system's preferred language, or English.
    pub fn system() -> Lang {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
            if let Ok(v) = std::env::var(var) {
                if !v.is_empty() && v != "C" && v != "POSIX" {
                    return Lang::from_code(&v).unwrap_or_default();
                }
            }
        }
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: takes no arguments and has no preconditions.
            let id = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
            return match id {
                0x0a => Lang::Es,
                0x0c => Lang::Fr,
                0x07 => Lang::De,
                0x16 => Lang::Pt,
                _ => Lang::En,
            };
        }
        #[allow(unreachable_code)]
        Lang::En
    }
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
}

pub fn set(lang: Lang) {
    CURRENT.with(|c| c.set(lang));
}

pub fn current() -> Lang {
    CURRENT.with(Cell::get)
}

fn index() -> &'static HashMap<&'static str, &'static [&'static str; 5]> {
    static INDEX: OnceLock<HashMap<&'static str, &'static [&'static str; 5]>> = OnceLock::new();
    INDEX.get_or_init(|| table::STRINGS.iter().map(|row| (row[0], row)).collect())
}

/// Every translation row: English, Spanish, French, German, Portuguese.
pub fn rows() -> &'static [[&'static str; 5]] {
    table::STRINGS
}

pub fn translate(lang: Lang, text: &str) -> &str {
    if lang == Lang::En {
        return text;
    }
    match index().get(text) {
        Some(row) => row[lang as usize],
        None => text,
    }
}

pub fn trs(text: &'static str) -> &'static str {
    translate(current(), text)
}

/// Translate into the current language.
pub fn tr(text: &str) -> &str {
    translate(current(), text)
}

/// Translate a template and fill its `{0}`, `{1}`, … placeholders.
pub fn trf(template: &str, args: &[&dyn Display]) -> String {
    let t = tr(template);
    let mut out = String::with_capacity(t.len() + 16);
    let mut rest = t;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}').and_then(|close| after[..close].parse::<usize>().ok().map(|i| (i, close))) {
            Some((i, close)) if i < args.len() => {
                use std::fmt::Write;
                let _ = write!(out, "{}", args[i]);
                rest = &after[close + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Format a number for use inside `trf`.
pub fn n0(v: f64) -> String {
    format!("{v:.0}")
}
pub fn n1(v: f64) -> String {
    format!("{v:.1}")
}
