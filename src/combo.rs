//! Combinaciones de teclas, leídas igual que Hyprland 0.57.2
//! (`parseKeyString` y `CBind::make`).

use std::ffi::{CString, c_char, c_int};
use std::fmt;

#[link(name = "xkbcommon")]
unsafe extern "C" {
    fn xkb_keysym_from_name(name: *const c_char, flags: c_int) -> u32;
}
const XKB_KEYSYM_CASE_INSENSITIVE: c_int = 1;

/// Código de una tecla según libxkbcommon, o `None` si no existe.
fn keysym(name: &str) -> Option<u32> {
    let name = CString::new(name).ok()?;
    // SAFETY: `name` termina en nulo y vive hasta que acaba la llamada, que solo lo lee.
    let sym = unsafe { xkb_keysym_from_name(name.as_ptr(), XKB_KEYSYM_CASE_INSENSITIVE) };
    (sym != 0).then_some(sym)
}

const MODIFIERS: [(&str, u32); 14] = [
    ("SUPER", 64),
    ("CTRL", 4),
    ("ALT", 8),
    ("SHIFT", 1),
    ("CAPS", 2),
    ("MOD2", 16),
    ("MOD3", 32),
    ("MOD5", 128),
    ("CONTROL", 4),
    ("MOD1", 8),
    ("MOD4", 64),
    ("WIN", 64),
    ("LOGO", 64),
    ("META", 64),
];
/// Los primeros nombres de `MODIFIERS` son los que se muestran; el resto son alias.
const SHOWN: usize = 8;

const SIDED: [(&str, u32); 10] = [
    ("SHIFT_L", 1),
    ("SHIFT_R", 1),
    ("CTRL_L", 4),
    ("CTRL_R", 4),
    ("CONTROL_L", 4),
    ("CONTROL_R", 4),
    ("ALT_L", 8),
    ("ALT_R", 8),
    ("SUPER_L", 64),
    ("SUPER_R", 64),
];

fn mask(table: &[(&str, u32)], token: &str) -> Option<u32> {
    table.iter().find(|(name, _)| name.eq_ignore_ascii_case(token)).map(|&(_, mask)| mask)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Sym(u32),
    Code(u32),
    Event(String),
}

impl Key {
    fn parse(token: &str) -> Option<Self> {
        let event = ["mouse:", "switch:"].iter().any(|p| token.starts_with(p))
            || ["catchall", "mouse_down", "mouse_up", "mouse_left", "mouse_right"].contains(&token);
        if event {
            return Some(Self::Event(token.to_owned()));
        }
        match token.strip_prefix("code:") {
            Some(code) => code.parse().ok().map(Self::Code),
            None => keysym(token).map(Self::Sym),
        }
    }
}

/// Una combinación normalizada. Dos son iguales si Hyprland responde a las mismas teclas.
#[derive(Debug, Clone)]
pub struct Combo {
    pub(crate) mods: u32,
    keys: Vec<Key>,
    names: Vec<String>,
}

impl PartialEq for Combo {
    fn eq(&self, other: &Self) -> bool {
        self.mods == other.mods && self.keys == other.keys
    }
}

/// Motivo por el que Hyprland rechaza una combinación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComboError {
    Empty,
    Repeated(String),
    NoTrigger,
    ModifierAfterKey(String),
    UnknownKey(String),
    MixedEvent,
}

impl Combo {
    pub fn parse(text: &str) -> Result<Self, ComboError> {
        let tokens: Vec<&str> = text.split('+').filter(|t| !t.is_empty()).map(str::trim).collect();
        if tokens.is_empty() || tokens.contains(&"") {
            return Err(ComboError::Empty);
        }
        for (i, token) in tokens.iter().enumerate() {
            if tokens[..i].iter().any(|t| t.eq_ignore_ascii_case(token)) {
                return Err(ComboError::Repeated((*token).to_owned()));
            }
        }

        let mut combo = Self { mods: 0, keys: Vec::new(), names: Vec::new() };
        let (mut events, mut ordinary) = (0, 0);
        for token in tokens {
            let (plain, sided) = (mask(&MODIFIERS, token), mask(&SIDED, token));
            if let Some(mask) = plain.or(sided) {
                if events + ordinary > 0 {
                    return Err(ComboError::ModifierAfterKey(token.to_owned()));
                }
                combo.mods |= mask;
                if plain.is_some() {
                    continue;
                }
            }
            let key = Key::parse(token).ok_or_else(|| ComboError::UnknownKey(token.to_owned()))?;
            match key {
                Key::Event(_) => events += 1,
                _ if sided.is_none() => ordinary += 1,
                _ => {}
            }
            combo.keys.push(key);
            combo.names.push(token.to_owned());
        }
        if combo.keys.is_empty() {
            return Err(ComboError::NoTrigger);
        }
        if events > 1 || (events == 1 && ordinary > 0) {
            return Err(ComboError::MixedEvent);
        }
        combo.keys.sort();
        Ok(combo)
    }

    /// Como `parse`, pero admite espacios en lugar de `+` ("SUPER SHIFT + S").
    pub(crate) fn parse_lenient(text: &str) -> Option<Self> {
        Self::parse(&text.replace('+', " ").split_whitespace().collect::<Vec<_>>().join("+")).ok()
    }

    /// Las teclas, sin los modificadores.
    pub fn key(&self) -> String {
        self.names.join(" + ")
    }

    /// Interpreta solo modificadores, como "SUPER + SHIFT", y devuelve su máscara.
    pub(crate) fn parse_modifiers(text: &str) -> Option<u32> {
        text.split('+').map(|token| mask(&MODIFIERS, token.trim())).try_fold(0, |all, mask| Some(all | mask?))
    }

    /// La misma tecla con otros modificadores.
    pub(crate) fn with_modifiers(mut self, mods: u32) -> Self {
        self.mods = mods;
        self
    }

    /// Última tecla, tal como la muestra `hyprctl binds -j`.
    pub(crate) fn last_name(&self) -> &str {
        self.names.last().map_or("", String::as_str)
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, mask) in &MODIFIERS[..SHOWN] {
            if self.mods & mask != 0 {
                write!(f, "{name} + ")?;
            }
        }
        write!(f, "{}", self.key())
    }
}

/// Nombre correcto de teclas que se suelen escribir mal.
pub fn suggest_key(wrong: &str) -> Option<&'static str> {
    const NAMES: [(&str, &str); 20] = [
        ("enter", "Return"),
        ("intro", "Return"),
        ("esc", "Escape"),
        ("del", "Delete"),
        ("ins", "Insert"),
        ("spacebar", "space"),
        ("pageup", "Prior"),
        ("pgup", "Prior"),
        ("pagedown", "Next"),
        ("pgdn", "Next"),
        ("printscreen", "Print"),
        (",", "comma"),
        (".", "period"),
        ("/", "slash"),
        ("\\", "backslash"),
        ("-", "minus"),
        ("=", "equal"),
        (";", "semicolon"),
        ("'", "apostrophe"),
        ("`", "grave"),
    ];
    NAMES.iter().find(|(name, _)| name.eq_ignore_ascii_case(wrong)).map(|&(_, right)| right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(text: &str) -> Combo {
        Combo::parse(text).unwrap()
    }

    #[test]
    fn order_case_and_aliases_do_not_matter() {
        for same in ["SHIFT + SUPER + Return", "super+shift+RETURN", "MOD4 + SHIFT + return", "WIN + SHIFT + Return"] {
            assert_eq!(combo("SUPER + SHIFT + Return"), combo(same), "{same}");
        }
    }

    #[test]
    fn different_keys_or_modifiers_are_different() {
        for other in ["SUPER + Return", "SUPER + SHIFT + KP_Enter", "SUPER + SHIFT + code:36"] {
            assert_ne!(combo("SUPER + SHIFT + Return"), combo(other), "{other}");
        }
    }

    #[test]
    fn invalid_combos_are_rejected_like_hyprland() {
        let error = |text| Combo::parse(text).unwrap_err();
        assert_eq!(error(""), ComboError::Empty);
        assert_eq!(error("SUPER + "), ComboError::Empty);
        assert_eq!(error("SUPER + a + A"), ComboError::Repeated("A".into()));
        assert_eq!(error("SUPER + SHIFT"), ComboError::NoTrigger);
        assert_eq!(error("A + SUPER"), ComboError::ModifierAfterKey("SUPER".into()));
        assert_eq!(error("SUPER + Enter"), ComboError::UnknownKey("Enter".into()));
        assert_eq!(error("SUPER + mouse:272 + A"), ComboError::MixedEvent);
    }

    #[test]
    fn special_triggers_are_accepted() {
        for text in ["SUPER + mouse:272", "ALT + ALT_L", "XF86AudioMute", "code:24", "SUPER + mouse_down", "SUPER + 1"]
        {
            assert!(Combo::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn it_is_shown_with_modifiers_in_a_fixed_order() {
        assert_eq!(combo("shift + MOD4 + Return").to_string(), "SUPER + SHIFT + Return");
    }

    #[test]
    fn suggested_names_exist() {
        for wrong in ["Enter", "esc", "PgUp", ",", "`"] {
            assert!(keysym(suggest_key(wrong).unwrap()).is_some(), "{wrong}");
            assert!(keysym(wrong).is_none(), "{wrong} ya es válido");
        }
    }
}
