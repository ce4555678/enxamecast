//! Language of the backend messages (errors, default names). English is the default;
//! the interface reports the user's choice through the `set_language` command.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Pt,
    Es,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

impl Lang {
    /// Accepts "en", "pt", "pt-BR", "es", "es-419"… (only the prefix matters).
    pub fn from_code(code: &str) -> Option<Lang> {
        match code.split(['-', '_']).next()?.to_ascii_lowercase().as_str() {
            "en" => Some(Lang::En),
            "pt" => Some(Lang::Pt),
            "es" => Some(Lang::Es),
            _ => None,
        }
    }
}

/// Current language of the backend messages.
pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::Pt,
        2 => Lang::Es,
        _ => Lang::En,
    }
}

pub fn set_current(lang: Lang) {
    let v = match lang {
        Lang::En => 0,
        Lang::Pt => 1,
        Lang::Es => 2,
    };
    CURRENT.store(v, Ordering::Relaxed);
}

/// Picks the text in the current language: `tr!("pt", "en", "es")`, with optional
/// `format!` arguments (all three versions use the same names). Returns `String`.
#[macro_export]
macro_rules! tr {
    ($pt:literal, $en:literal, $es:literal $(,)?) => {
        match $crate::lang::current() {
            $crate::lang::Lang::Pt => format!($pt),
            $crate::lang::Lang::En => format!($en),
            $crate::lang::Lang::Es => format!($es),
        }
    };
    ($pt:literal, $en:literal, $es:literal, $($arg:tt)+) => {
        match $crate::lang::current() {
            $crate::lang::Lang::Pt => format!($pt, $($arg)+),
            $crate::lang::Lang::En => format!($en, $($arg)+),
            $crate::lang::Lang::Es => format!($es, $($arg)+),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(Lang::from_code("pt-BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_code("es"), Some(Lang::Es));
        assert_eq!(Lang::from_code("EN_us"), Some(Lang::En));
        assert_eq!(Lang::from_code("fr"), None);
    }
}
