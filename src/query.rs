//! Preguntas sobre un análisis ya hecho: qué hace una combinación y cuáles quedan libres.

use crate::{Bind, Combo, Report};

/// Si `bind` se activa al pulsar `combo`, en el submapa que sea.
fn answers(bind: &Bind, combo: &Combo) -> bool {
    let any_modifier = bind.flags.iter().any(|f| f == "ignore_mods");
    Combo::parse(&bind.keys).is_ok_and(|own| {
        let own = if any_modifier { own.with_modifiers(combo.mods) } else { own };
        own == *combo
    })
}

/// Deja en el informe solo lo que tiene que ver con una combinación.
///
/// `keys` puede ser una combinación que Hyprland rechaza: si la configuración la usa,
/// se conserva el problema.
pub fn explain(mut report: Report, keys: &str) -> Report {
    let combo = Combo::parse(keys).ok();
    let plain = |text: &str| text.replace(' ', "").to_lowercase();
    report.binds.retain(|b| combo.as_ref().is_some_and(|c| answers(b, c)));
    report.diagnostics.retain(|d| match (&d.problem, &combo) {
        (problem, _) if problem.is_incomplete() => true,
        (_, Some(combo)) => Combo::parse(&d.combo).is_ok_and(|c| c == *combo),
        (_, None) => !d.combo.is_empty() && plain(&d.combo) == plain(keys),
    });
    report
}

/// Teclas que existen en casi cualquier teclado.
const KEYS: [&str; 64] = [
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "Return",
    "space",
    "Tab",
    "Escape",
    "BackSpace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "Prior",
    "Next",
    "Left",
    "Right",
    "Up",
    "Down",
    "Print",
];

/// Combinaciones sin usar con esos modificadores, fuera de los submapas.
/// Devuelve `None` si `modifiers` no son solo modificadores.
pub fn free(binds: &[Bind], modifiers: &str) -> Option<Vec<Combo>> {
    let mods = Combo::parse_modifiers(modifiers)?;
    let global: Vec<&Bind> =
        binds.iter().filter(|b| b.submap.is_empty() || b.flags.iter().any(|f| f == "submap_universal")).collect();
    let combos = KEYS.iter().filter_map(|key| Some(Combo::parse(key).ok()?.with_modifiers(mods)));
    Some(combos.filter(|combo| !global.iter().any(|b| answers(b, combo))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;

    fn bind(keys: &str, submap: &str, flags: &[&str]) -> Bind {
        Bind {
            id: 0,
            keys: keys.into(),
            submap: submap.into(),
            flags: flags.iter().map(|f| (*f).into()).collect(),
            device: String::new(),
            desc: String::new(),
            action: Action { kind: "exec_cmd".into(), arg: "x".into(), extra: String::new() },
            at: Vec::new(),
        }
    }

    fn is_free(binds: &[Bind], modifiers: &str, combo: &str) -> bool {
        free(binds, modifiers).unwrap().contains(&Combo::parse(combo).unwrap())
    }

    #[test]
    fn all_offered_keys_exist() {
        assert_eq!(free(&[], "SUPER").unwrap().len(), KEYS.len());
    }

    #[test]
    fn a_used_key_is_not_free_however_it_is_written() {
        assert!(!is_free(&[bind("SHIFT + MOD4 + a", "", &[])], "SUPER + SHIFT", "SUPER + SHIFT + A"));
        assert!(is_free(&[bind("SUPER + a", "", &[])], "SUPER + SHIFT", "SUPER + SHIFT + A"));
    }

    #[test]
    fn submaps_do_not_use_up_global_keys_unless_universal() {
        assert!(is_free(&[bind("SUPER + A", "resize", &[])], "SUPER", "SUPER + A"));
        assert!(!is_free(&[bind("SUPER + A", "resize", &["submap_universal"])], "SUPER", "SUPER + A"));
    }

    #[test]
    fn a_bind_that_ignores_modifiers_uses_all_of_them() {
        assert!(!is_free(&[bind("F1", "", &["ignore_mods"])], "CTRL + ALT", "CTRL + ALT + F1"));
    }

    #[test]
    fn only_modifiers_are_accepted() {
        for wrong in ["", "SUPER + A", "SUPERR", "SUPER SHIFT"] {
            assert!(free(&[], wrong).is_none(), "{wrong}");
        }
    }
}
