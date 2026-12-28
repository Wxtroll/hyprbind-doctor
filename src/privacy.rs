//! Quita los datos personales de un análisis para poder publicarlo.

use crate::command::program;
use crate::{Action, ComboError, Loc, Problem, Report};

/// Quién usa el equipo, para poder borrarlo del informe.
pub struct Identity {
    pub home: String,
    pub user: String,
}

impl Identity {
    /// `~` para lo que está en la carpeta personal; fuera de ella y del sistema, solo el nombre del archivo.
    pub fn path(&self, path: &str) -> String {
        let inside = path.strip_prefix(self.home.trim_end_matches('/')).filter(|rest| rest.starts_with('/'));
        let short = match inside {
            Some(rest) if self.home.len() > 1 => format!("~{rest}"),
            _ if !path.starts_with('/') || path.starts_with("/usr/") || path.starts_with("/etc/") => path.to_owned(),
            _ => format!(".../{}", path.rsplit('/').next().unwrap_or_default()),
        };
        self.text(&short)
    }

    /// Sustituye el nombre de usuario cuando no forma parte de otra palabra.
    fn text(&self, text: &str) -> String {
        let in_word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
        let same = |(a, b): (&char, &char)| a.to_lowercase().eq(b.to_lowercase());
        let user: Vec<char> = self.user.chars().collect();
        let text: Vec<char> = text.chars().collect();
        let mut clean = String::new();
        let mut i = 0;
        while let Some(&c) = text.get(i) {
            let end = i + user.len();
            let found = !user.is_empty()
                && text.get(i..end).is_some_and(|part| part.iter().zip(&user).all(same))
                && !in_word(text[..i].last())
                && !in_word(text.get(end));
            if found {
                clean.push_str("USER");
                i = end;
            } else {
                clean.push(c);
                i += 1;
            }
        }
        clean
    }

    /// De un comando solo queda el programa, y de lo demás, el tipo de acción.
    fn action(&self, action: &mut Action) {
        let shown = match action.kind.as_str() {
            "exec_cmd" | "exec_raw" => program(&action.arg).map_or("...".to_owned(), |name| self.path(name)),
            _ => String::new(),
        };
        action.kind = self.text(&action.kind);
        action.arg = shown;
        action.extra.clear();
    }
}

/// Devuelve el análisis sin rutas personales, usuario, argumentos ni descripciones.
pub fn anonymize(mut report: Report, who: &Identity) -> Report {
    let trace = |at: &mut Vec<Loc>| at.iter_mut().for_each(|loc| loc.file = who.path(&loc.file));
    for bind in &mut report.binds {
        trace(&mut bind.at);
        who.action(&mut bind.action);
        bind.desc.clear();
        bind.device.clear();
        bind.submap = who.text(&bind.submap);
    }
    for diagnostic in &mut report.diagnostics {
        diagnostic.combo = who.text(&diagnostic.combo);
        diagnostic.submap = who.text(&diagnostic.submap);
        for origin in &mut diagnostic.origins {
            trace(&mut origin.at);
            if let Some(action) = &mut origin.action {
                who.action(action);
            }
        }
        match &mut diagnostic.problem {
            Problem::Duplicate { reloaded: Some(file), .. } | Problem::FileLoadedTwice { file, .. } => {
                *file = who.path(file);
            }
            Problem::MissingProgram { program } => *program = who.path(program),
            Problem::UnbindNoEffect { written, registered } => {
                *written = who.text(written);
                *registered = who.text(registered);
            }
            Problem::UnbindNoMatch { written, .. } => *written = who.text(written),
            Problem::UnbindOtherSubmap { submaps } => submaps.iter_mut().for_each(|s| *s = who.text(s)),
            Problem::UnknownKey { key, .. } => *key = who.text(key),
            Problem::InvalidCombo { reason: ComboError::Repeated(key) | ComboError::ModifierAfterKey(key) } => {
                *key = who.text(key);
            }
            // Un mensaje de Lua puede llevar cualquier texto de la configuración.
            Problem::ConfigError { message } => message.clear(),
            Problem::Duplicate { reloaded: None, .. }
            | Problem::Conflict
            | Problem::DuplicateCleaned
            | Problem::InvalidCombo { .. }
            | Problem::Unverifiable
            | Problem::LiveMismatch { .. }
            | Problem::LimitReached => {}
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::{Identity, anonymize};
    use crate::{Action, Bind, Loc, Report};

    fn who() -> Identity {
        Identity { home: "/home/ana".into(), user: "ana".into() }
    }

    #[test]
    fn personal_paths_are_shortened() {
        for (path, shown) in [
            ("/home/ana/.config/hypr/a.lua", "~/.config/hypr/a.lua"),
            ("/home/anabel/a.lua", ".../a.lua"),
            ("/mnt/disco-de-ana/privado/a.lua", ".../a.lua"),
            ("/usr/share/hypr/a.lua", "/usr/share/hypr/a.lua"),
            ("~/dotfiles/ana/a.lua", "~/dotfiles/USER/a.lua"),
            ("kitty", "kitty"),
        ] {
            assert_eq!(who().path(path), shown);
        }
    }

    #[test]
    fn user_name_is_only_replaced_as_a_word() {
        assert_eq!(who().text("ventana de Ana (ana)"), "ventana de USER (USER)");
    }

    #[test]
    fn user_name_can_have_punctuation() {
        let who = Identity { home: "/home/ana".into(), user: "ana-maria.lopez".into() };
        assert_eq!(who.path("/etc/ana-maria.lopez/a.lua"), "/etc/USER/a.lua");
        assert_eq!(who.text("de ana-maria.lopez2 y ANA-MARIA.LOPEZ"), "de ana-maria.lopez2 y USER");
        let accent = Identity { home: String::new(), user: "ñu".into() };
        assert_eq!(accent.text("Ñu, ñus y ñu"), "USER, ñus y USER");
    }

    #[test]
    fn missing_identity_changes_nothing_else() {
        let nobody = Identity { home: String::new(), user: String::new() };
        assert_eq!(nobody.path("/usr/bin/a"), "/usr/bin/a");
        assert_eq!(nobody.path("/home/ana/a"), ".../a");
    }

    #[test]
    fn binds_keep_nothing_private() {
        let bind = Bind {
            id: 0,
            keys: "SUPER + A".into(),
            submap: "de ana".into(),
            flags: Vec::new(),
            device: "tok3n".into(),
            desc: "tok3n".into(),
            action: Action { kind: "exec_cmd".into(), arg: "curl tok3n".into(), extra: "tok3n".into() },
            at: vec![Loc { file: "/home/ana/a.lua".into(), line: 1 }],
        };
        let report = anonymize(Report { binds: vec![bind], matches: None, diagnostics: Vec::new() }, &who());
        let shown = format!("{report:?}");
        assert!(!shown.contains("tok3n") && !shown.contains("ana"), "{shown}");
        assert!(shown.contains("curl"), "{shown}");
    }
}
