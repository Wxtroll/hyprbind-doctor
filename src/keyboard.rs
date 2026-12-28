//! El teclado que dibuja la ventana: qué tecla va en cada sitio y qué atajos tiene.

use crate::combo::Combo;
use crate::query::combo;
use crate::text::Lang;
use crate::{Bind, Diagnostic, Layout, Problem, Report, Severity};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null;

/// Modificadores que se pueden elegir en el dibujo, con su máscara.
pub const MODIFIERS: [(&str, u32); 4] = [("SUPER", 64), ("CTRL", 4), ("ALT", 8), ("SHIFT", 1)];

/// Una tecla del dibujo.
#[derive(Debug, Clone)]
pub struct Key {
    pub label: String,
    /// Máscara, si es uno de los modificadores que se pueden elegir.
    pub modifier: Option<u32>,
    pub column: i32,
    pub row: i32,
    pub width: i32,
    pub height: i32,
    /// Código de XKB, el que Hyprland llama `code:N`.
    code: u32,
    /// Nombre de la tecla sin modificadores. Vacío si la distribución no la usa.
    name: String,
}

/// Columnas de la cuadrícula: quince teclas de cuatro cuartos.
pub const COLUMNS: i32 = 60;

/// Filas de un teclado ISO, con los códigos de XKB.
const ROWS: [&[u32]; 6] = [
    &[9, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 95, 96, 119],
    &[49, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22],
    &[23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, ENTER],
    &[66, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 51],
    &[50, 94, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 111, 115],
    &[37, 133, 64, 65, 107, 113, 116, 114],
];

/// Ancho de una tecla, en cuartos.
fn width(code: u32) -> i32 {
    match code {
        65 => 25,
        50 => 9,
        22 => 8,
        66 | 133 => 7,
        9 | 119 | 23 | ENTER | 37 | 64 => 6,
        51 | 61 => 3,
        _ => 4,
    }
}

/// Ocupa dos filas.
const ENTER: u32 = 36;

fn modifier(code: u32) -> Option<(&'static str, u32)> {
    let index = [133, 37, 64, 50].iter().position(|&c| c == code)?;
    Some(MODIFIERS[index])
}

/// Las teclas del dibujo, con las letras de esa distribución.
pub fn keys(layout: &Layout, lang: Lang) -> Vec<Key> {
    let keymap = Keymap::new(layout).or_else(|| Keymap::new(&Layout::default()));
    let mut keys = Vec::new();
    for (row, codes) in (0..).zip(ROWS) {
        let mut column = 0;
        for &code in codes {
            let width = width(code);
            let sym = keymap.as_ref().map_or(0, |k| k.sym(code));
            let (name, modifier) = (name(sym), modifier(code));
            keys.push(Key {
                label: modifier.map_or_else(|| label(sym, &name, lang), |(name, _)| name.to_owned()),
                modifier: modifier.map(|(_, mask)| mask),
                column,
                row,
                width,
                height: if code == ENTER { 2 } else { 1 },
                code,
                name,
            });
            column += width;
        }
    }
    keys
}

impl Key {
    /// La combinación con esos modificadores, como se escribe en la configuración.
    pub fn combo(&self, mods: u32) -> String {
        let name = match self.name.as_str() {
            "" => format!("code:{}", self.code),
            letter if letter.len() == 1 => letter.to_uppercase(),
            name => name.to_owned(),
        };
        match held(mods).as_str() {
            "" => name,
            held => format!("{held} + {name}"),
        }
    }

    /// Las dos formas de nombrarla: por su nombre y por su código.
    fn is(&self, combo: &Combo) -> bool {
        [&self.name, &format!("code:{}", self.code)]
            .into_iter()
            .filter_map(|name| Combo::parse(name).ok())
            .any(|own| own.with_modifiers(combo.mods) == *combo)
    }
}

/// Los modificadores de una máscara, como "SUPER + SHIFT".
pub fn held(mods: u32) -> String {
    let names: Vec<_> = MODIFIERS.iter().filter(|(_, mask)| mods & mask != 0).map(|&(name, _)| name).collect();
    names.join(" + ")
}

/// Los atajos de una combinación y sus problemas.
#[derive(Debug, Default)]
pub struct Slot<'a> {
    pub binds: Vec<&'a Bind>,
    pub diagnostics: Vec<&'a Diagnostic>,
}

/// De qué color va una tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Free,
    Used,
    Warning,
    Error,
}

impl Slot<'_> {
    pub fn cap(&self) -> Cap {
        match self.diagnostics.iter().map(|d| d.severity()).min() {
            Some(Severity::Error) => Cap::Error,
            Some(Severity::Warning) => Cap::Warning,
            _ if self.binds.is_empty() => Cap::Free,
            _ => Cap::Used,
        }
    }

    /// Cuántas veces está definida, si eso es un problema.
    pub fn times(&self) -> Option<usize> {
        let repeated = |d: &&&Diagnostic| matches!(d.problem, Problem::Duplicate { .. } | Problem::Conflict);
        self.diagnostics.iter().find(repeated).map(|d| d.origins.len())
    }
}

/// Lo que hay asignado con unos modificadores.
#[derive(Debug)]
pub struct Board<'a> {
    /// Uno por tecla del dibujo, en el mismo orden. Sin los atajos de los submapas.
    pub slots: Vec<Slot<'a>>,
    /// Lo que no cabe en el dibujo: ratón, teclas especiales y submapas. Con la tecla y el submapa.
    pub others: Vec<(String, &'a str, Slot<'a>)>,
}

/// Reparte los atajos y los problemas que usan justo esos modificadores.
pub fn board<'a>(report: &'a Report, keys: &[Key], mods: u32) -> Board<'a> {
    let mut board = Board { slots: keys.iter().map(|_| Slot::default()).collect(), others: Vec::new() };
    for bind in &report.binds {
        let Some(combo) = combo(bind, mods).filter(|c| c.mods == mods) else { continue };
        let submap = if bind.has("submap_universal") { "" } else { bind.submap.as_str() };
        board.slot(keys, &combo, submap).binds.push(bind);
    }
    for diagnostic in &report.diagnostics {
        let Ok(combo) = Combo::parse(&diagnostic.combo) else { continue };
        if combo.mods == mods {
            board.slot(keys, &combo, &diagnostic.submap).diagnostics.push(diagnostic);
        }
    }
    board
}

impl<'a> Board<'a> {
    fn slot(&mut self, keys: &[Key], combo: &Combo, submap: &'a str) -> &mut Slot<'a> {
        let drawn = keys.iter().position(|key| submap.is_empty() && key.modifier.is_none() && key.is(combo));
        if let Some(index) = drawn {
            return &mut self.slots[index];
        }
        let name = combo.key();
        let same = |(key, map, _): &(String, &str, Slot)| key.eq_ignore_ascii_case(&name) && *map == submap;
        let index = self.others.iter().position(same).unwrap_or_else(|| {
            self.others.push((name, submap, Slot::default()));
            self.others.len() - 1
        });
        &mut self.others[index].2
    }
}

/// Los modificadores de una combinación y su tecla del dibujo, si está.
/// Devuelve `None` si no es válida o usa modificadores que no se pueden elegir.
pub fn locate(keys: &[Key], diagnostic: &Diagnostic) -> Option<(u32, Option<usize>)> {
    let combo = Combo::parse(&diagnostic.combo).ok()?;
    let known = MODIFIERS.iter().fold(0, |all, (_, mask)| all | mask);
    let key = keys.iter().position(|k| diagnostic.submap.is_empty() && k.modifier.is_none() && k.is(&combo));
    (combo.mods & !known == 0).then_some((combo.mods, key))
}

/// Lo que se lee en la tecla: el carácter que escribe o un nombre corto.
fn label(sym: u32, name: &str, lang: Lang) -> String {
    let text = match name {
        "Escape" => "Esc",
        "Delete" => lang.pick("Supr", "Del"),
        "BackSpace" => lang.pick("Retroceso", "Backspace"),
        "Return" => "Enter",
        "Caps_Lock" => lang.pick("Bloq", "Caps"),
        "space" => lang.pick("Espacio", "Space"),
        "Print" => lang.pick("Impr", "PrtSc"),
        "End" => lang.pick("Fin", "End"),
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        "dead_acute" => "´",
        "dead_grave" => "`",
        "dead_circumflex" => "^",
        "dead_diaeresis" => "¨",
        "dead_tilde" => "~",
        "dead_cedilla" => "¸",
        "dead_abovering" => "°",
        "dead_caron" => "ˇ",
        _ => {
            // SAFETY: la función solo calcula a partir del número.
            let char = char::from_u32(unsafe { xkb_keysym_to_utf32(sym) }).filter(|c| !c.is_control());
            return char.map_or_else(|| name.to_owned(), |c| c.to_uppercase().collect());
        }
    };
    text.to_owned()
}

/// Nombre de una tecla según libxkbcommon.
fn name(sym: u32) -> String {
    let mut buffer = [0u8; 64];
    // SAFETY: se escribe como mucho `buffer.len()` bytes, con un nulo al final.
    let written = unsafe { xkb_keysym_get_name(sym, buffer.as_mut_ptr().cast(), buffer.len()) };
    match CStr::from_bytes_until_nul(&buffer) {
        Ok(name) if sym != 0 && written > 0 => name.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

#[repr(C)]
struct RuleNames {
    rules: *const c_char,
    model: *const c_char,
    layout: *const c_char,
    variant: *const c_char,
    options: *const c_char,
}

#[link(name = "xkbcommon")]
unsafe extern "C" {
    fn xkb_context_new(flags: c_int) -> *mut c_void;
    fn xkb_context_unref(context: *mut c_void);
    fn xkb_keymap_new_from_names(context: *mut c_void, names: *const RuleNames, flags: c_int) -> *mut c_void;
    fn xkb_keymap_unref(keymap: *mut c_void);
    fn xkb_keymap_key_get_syms_by_level(
        keymap: *mut c_void,
        key: u32,
        layout: u32,
        level: u32,
        syms: *mut *const u32,
    ) -> c_int;
    fn xkb_keysym_get_name(sym: u32, buffer: *mut c_char, size: usize) -> c_int;
    fn xkb_keysym_to_utf32(sym: u32) -> u32;
}

/// Una distribución ya leída por libxkbcommon.
struct Keymap(*mut c_void);

impl Keymap {
    fn new(layout: &Layout) -> Option<Self> {
        let text = |text: &str| CString::new(text).ok();
        let (name, variant, options) = (text(&layout.layout)?, text(&layout.variant)?, text(&layout.options)?);
        let names = RuleNames {
            rules: null(),
            model: null(),
            layout: name.as_ptr(),
            variant: variant.as_ptr(),
            options: options.as_ptr(),
        };
        // SAFETY: los textos terminan en nulo y viven hasta el final de la función. El mapa guarda
        // su propia referencia al contexto, así que la nuestra se puede soltar aquí.
        let keymap = unsafe {
            let context = xkb_context_new(0);
            if context.is_null() {
                return None;
            }
            let keymap = xkb_keymap_new_from_names(context, &raw const names, 0);
            xkb_context_unref(context);
            keymap
        };
        (!keymap.is_null()).then_some(Self(keymap))
    }

    /// La tecla sin modificadores en la primera distribución, que es la que mira Hyprland.
    fn sym(&self, code: u32) -> u32 {
        let mut syms = null();
        // SAFETY: el mapa es válido mientras exista `self`, y si devuelve `n`, `syms` apunta a `n` números.
        unsafe {
            match xkb_keymap_key_get_syms_by_level(self.0, code, 0, 0, &raw mut syms) {
                n if n > 0 => *syms,
                _ => 0,
            }
        }
    }
}

impl Drop for Keymap {
    fn drop(&mut self) {
        // SAFETY: es la única referencia, creada en `new`.
        unsafe { xkb_keymap_unref(self.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Origin};

    fn latam() -> Vec<Key> {
        keys(&Layout { layout: "latam".into(), ..Layout::default() }, Lang::Es)
    }

    fn find<'a>(keys: &'a [Key], label: &str) -> &'a Key {
        keys.iter().find(|k| k.label == label).unwrap_or_else(|| panic!("no está {label}"))
    }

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

    fn report(binds: Vec<Bind>) -> Report {
        Report { binds, matches: None, diagnostics: Vec::new() }
    }

    fn cap(report: &Report, mods: u32, label: &str) -> Cap {
        let keys = latam();
        let index = keys.iter().position(|k| k.label == label).unwrap();
        board(report, &keys, mods).slots[index].cap()
    }

    #[test]
    fn every_row_fills_the_grid() {
        for row in 0..6 {
            let own = latam().iter().filter(|k| k.row <= row && row < k.row + k.height).map(|k| k.width).sum::<i32>();
            assert_eq!(own, COLUMNS, "fila {row}");
        }
    }

    #[test]
    fn letters_follow_the_layout() {
        assert_eq!(find(&latam(), "Ñ").combo(64), "SUPER + ntilde");
        let french = keys(&Layout { layout: "fr".into(), ..Layout::default() }, Lang::En);
        assert_eq!((find(&french, "A").row, find(&french, "A").column), (2, 6), "AZERTY");
        assert_eq!(find(&french, "Del").combo(0), "Delete");
    }

    #[test]
    fn an_impossible_layout_does_not_leave_the_drawing_empty() {
        let keys = keys(&Layout { layout: "no-existe".into(), ..Layout::default() }, Lang::Es);
        assert_eq!(find(&keys, "Enter").combo(64), "SUPER + Return");
    }

    #[test]
    fn every_name_is_accepted_by_hyprland() {
        for key in latam() {
            assert!(Combo::parse(&key.combo(0)).is_ok(), "{key:?}");
        }
    }

    #[test]
    fn a_key_is_used_by_name_or_by_code() {
        assert_eq!(cap(&report(vec![bind("MOD4 + q", "", &[])]), 64, "Q"), Cap::Used);
        assert_eq!(cap(&report(vec![bind("SUPER + code:24", "", &[])]), 64, "Q"), Cap::Used);
        assert_eq!(cap(&report(vec![bind("SUPER + Q", "", &[])]), 65, "Q"), Cap::Free);
        assert_eq!(cap(&report(vec![bind("Q", "", &["ignore_mods"])]), 65, "Q"), Cap::Used);
    }

    #[test]
    fn what_is_not_drawn_is_listed_apart() {
        let report = report(vec![
            bind("SUPER + mouse:272", "", &["mouse"]),
            bind("SUPER + Q", "resize", &[]),
            bind("SUPER + SUPER_L", "", &["release"]),
        ]);
        let keys = latam();
        let board = board(&report, &keys, 64);
        let others: Vec<_> = board.others.iter().map(|(key, submap, _)| (key.as_str(), *submap)).collect();
        assert_eq!(others, [("mouse:272", ""), ("Q", "resize"), ("SUPER_L", "")]);
        assert!(board.slots.iter().all(|s| s.cap() == Cap::Free));
    }

    #[test]
    fn problems_colour_their_key_and_can_be_located() {
        let mut report = report(vec![bind("SUPER + Return", "", &[]), bind("SUPER + Return", "", &[])]);
        let origins: Vec<_> = report.binds.iter().map(Origin::from).collect();
        let problem = Problem::Duplicate { confirmed: true, reloaded: None };
        report.diagnostics =
            vec![Diagnostic { problem, combo: "SUPER + Return".into(), submap: String::new(), origins }];
        let keys = latam();
        let (mods, key) = locate(&keys, &report.diagnostics[0]).unwrap();
        assert_eq!((mods, keys[key.unwrap()].label.as_str()), (64, "Enter"));
        let board = board(&report, &keys, mods);
        assert_eq!((board.slots[key.unwrap()].cap(), board.slots[key.unwrap()].times()), (Cap::Error, Some(2)));
    }

    #[test]
    fn held_modifiers_are_written_in_order() {
        assert_eq!(held(64 | 1), "SUPER + SHIFT");
        assert_eq!(held(0), "");
        assert!(MODIFIERS.iter().all(|pair| crate::combo::MODIFIERS.contains(pair)));
    }
}
