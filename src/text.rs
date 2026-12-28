//! Todos los textos que ve el usuario, en español e inglés.

use crate::cli::UsageError;
use hyprbind_doctor::{Action, ComboError, Diagnostic, Error, Problem, Severity, suggest_key};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    /// Idioma según las variables habituales: manda la primera que no esté vacía.
    pub fn detect(var: impl Fn(&str) -> Option<String>) -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|name| var(name)).find(|v| !v.is_empty());
        if locale.is_some_and(|l| l.starts_with("es")) { Self::Es } else { Self::En }
    }

    pub fn pick<T>(self, es: T, en: T) -> T {
        match self {
            Self::Es => es,
            Self::En => en,
        }
    }
}

pub fn help(lang: Lang) -> &'static str {
    lang.pick(
        "\
Explica por qué un atajo de Hyprland no hace lo que debería. Nunca modifica tu configuración.

Uso: hyprbind-doctor [ORDEN] [OPCIONES]

Órdenes:
  (ninguna)           Revisa la configuración y muestra los problemas
  explain COMBINACIÓN Qué hace una combinación, por ejemplo: explain \"SUPER + Return\"
  free MODIFICADORES  Teclas libres con esos modificadores, por ejemplo: free \"SUPER + SHIFT\"
  report              Informe para foros, sin datos personales

Opciones:
  --json              Salida para scripts
  --config ARCHIVO    Analiza ese hyprland.lua, sin compararlo con Hyprland
  -h, --help          Muestra esta ayuda
  -V, --version       Muestra la versión

Código de salida: 0 sin errores ni avisos, 1 con errores o avisos, 2 si no se pudo analizar.
",
        "\
Explains why a Hyprland keybind does not do what it should. Never changes your configuration.

Usage: hyprbind-doctor [COMMAND] [OPTIONS]

Commands:
  (none)            Check the configuration and show the problems
  explain COMBO     What a combo does, for example: explain \"SUPER + Return\"
  free MODIFIERS    Unused keys with those modifiers, for example: free \"SUPER + SHIFT\"
  report            Report for forums, without personal data

Options:
  --json            Output for scripts
  --config FILE     Check that hyprland.lua, without comparing it with Hyprland
  -h, --help        Show this help
  -V, --version     Show the version

Exit code: 0 without errors or warnings, 1 with errors or warnings, 2 if the check was not possible.
",
    )
}

pub fn severity(severity: Severity, lang: Lang) -> &'static str {
    match severity {
        Severity::Error => "ERROR",
        Severity::Warning => lang.pick("AVISO", "WARNING"),
        Severity::Info => lang.pick("NOTA", "NOTE"),
    }
}

/// Lo que hace un atajo, en una línea.
pub fn action(action: &Action, lang: Lang) -> String {
    match (action.command(), action.kind.as_str()) {
        (Some(command), _) => command.to_owned(),
        (None, "function") => lang.pick("función de Lua", "Lua function").to_owned(),
        (None, kind) => format!("{kind} {}", action.arg).trim_end().to_owned(),
    }
}

fn submap_name(submap: &str, lang: Lang) -> String {
    if submap.is_empty() { lang.pick("general", "global").to_owned() } else { format!("\"{submap}\"") }
}

pub fn combo_error(error: &ComboError, lang: Lang) -> String {
    match error {
        ComboError::Empty => lang.pick("hay una tecla vacía", "there is an empty key").to_owned(),
        ComboError::Repeated(key) => {
            lang.pick(format!("la tecla {key} está repetida"), format!("the key {key} is repeated"))
        }
        ComboError::NoTrigger => lang
            .pick("solo tiene modificadores, falta la tecla", "it only has modifiers, the key is missing")
            .to_owned(),
        ComboError::ModifierAfterKey(key) => lang.pick(
            format!("el modificador {key} va detrás de la tecla"),
            format!("the modifier {key} comes after the key"),
        ),
        ComboError::UnknownKey(key) => {
            lang.pick(format!("la tecla \"{key}\" no existe"), format!("the key \"{key}\" does not exist"))
        }
        ComboError::MixedEvent => lang
            .pick("mezcla un botón o evento con otras teclas", "it mixes a button or event with other keys")
            .to_owned(),
    }
}

/// Qué pasa, sin repetir la combinación.
pub fn message(diagnostic: &Diagnostic, lang: Lang) -> String {
    let times = diagnostic.origins.len();
    match &diagnostic.problem {
        Problem::Duplicate { confirmed, reloaded } => {
            let mut text = lang.pick(
                format!("definido {times} veces con la misma acción"),
                format!("defined {times} times with the same action"),
            );
            text += match confirmed {
                true => lang.pick(". Hyprland las ejecuta todas", ". Hyprland runs all of them"),
                false => lang.pick(". Sin confirmar con Hyprland", ". Not confirmed with Hyprland"),
            };
            if let Some(file) = reloaded {
                text += &lang.pick(
                    format!(". La causa es que {file} se carga varias veces"),
                    format!(". The cause is that {file} is loaded several times"),
                );
            }
            text
        }
        Problem::Conflict => lang.pick(
            format!("{times} atajos distintos con las mismas teclas. Se ejecutan todos"),
            format!("{times} different binds on the same keys. All of them run"),
        ),
        Problem::DuplicateCleaned => {
            lang.pick("repetido, pero ya se limpió: solo queda el último", "repeated, but already cleaned: only the last one remains").to_owned()
        }
        Problem::UnbindNoEffect { written, registered } => lang.pick(
            format!("hl.unbind(\"{written}\") no quita nada, porque el atajo se escribió como \"{registered}\" y Hyprland compara el texto"),
            format!("hl.unbind(\"{written}\") removes nothing, because the bind was written as \"{registered}\" and Hyprland compares the text"),
        ),
        Problem::UnbindNoMatch { written, defined_later: true } => lang.pick(
            format!("hl.unbind(\"{written}\") no quita nada, porque el atajo se define más tarde"),
            format!("hl.unbind(\"{written}\") removes nothing, because the bind is defined later"),
        ),
        Problem::UnbindNoMatch { written, defined_later: false } => lang.pick(
            format!("hl.unbind(\"{written}\") no quita nada, porque no hay ningún atajo con esas teclas"),
            format!("hl.unbind(\"{written}\") removes nothing, because no bind uses those keys"),
        ),
        Problem::UnbindOtherSubmap { submaps } => {
            let names: Vec<_> = submaps.iter().map(|s| submap_name(s, lang)).collect();
            let names = names.join(", ");
            lang.pick(
                format!("al quitar este atajo también se borró en otro submapa: {names}"),
                format!("removing this bind also deleted it in another submap: {names}"),
            )
        }
        Problem::UnknownKey { key, .. } => {
            let reason = combo_error(&ComboError::UnknownKey(key.clone()), lang);
            lang.pick(format!("{reason}. Hyprland rechaza el atajo"), format!("{reason}. Hyprland rejects the bind"))
        }
        Problem::InvalidCombo { reason } => {
            let reason = combo_error(reason, lang);
            lang.pick(
                format!("combinación no válida: {reason}. Hyprland rechaza el atajo"),
                format!("invalid combo: {reason}. Hyprland rejects the bind"),
            )
        }
        Problem::MissingProgram { program } => lang.pick(
            format!("el programa \"{program}\" no está en el PATH de esta terminal"),
            format!("the program \"{program}\" is not in the PATH of this terminal"),
        ),
        Problem::Unverifiable => {
            lang.pick("no verificable: usa una función de Lua o sintaxis de shell", "cannot be verified: it uses a Lua function or shell syntax").to_owned()
        }
        Problem::FileLoadedTwice { file, times } => {
            lang.pick(format!("{file} se carga {times} veces"), format!("{file} is loaded {times} times"))
        }
        Problem::LiveMismatch { only_files, only_live } => lang.pick(
            format!("los archivos y Hyprland no coinciden: {only_files} atajos solo en los archivos y {only_live} solo en Hyprland"),
            format!("the files and Hyprland do not match: {only_files} binds only in the files and {only_live} only in Hyprland"),
        ),
        Problem::ConfigError { message } => {
            let text = lang.pick("error en la configuración", "error in the configuration");
            if message.is_empty() { text.to_owned() } else { format!("{text}: {message}") }
        }
        Problem::LimitReached => lang.pick(
            "la configuración no termina de cargar. Solo se analizó lo leído hasta el corte",
            "the configuration does not finish loading. Only what was read before stopping was checked",
        ).to_owned(),
    }
}

/// El cambio propuesto, cuando hay uno claro.
pub fn suggestion(diagnostic: &Diagnostic, lang: Lang) -> Option<String> {
    let text = match &diagnostic.problem {
        Problem::Duplicate { reloaded: Some(file), .. } => {
            lang.pick(format!("Carga {file} una sola vez."), format!("Load {file} only once."))
        }
        Problem::Duplicate { reloaded: None, .. } => {
            lang.pick("Deja solo una de estas líneas.", "Keep only one of these lines.").to_owned()
        }
        Problem::Conflict => lang
            .pick(
                "Si no es a propósito, quita una de estas líneas o cámbiale la tecla.",
                "Unless it is on purpose, remove one of these lines or change its key.",
            )
            .to_owned(),
        Problem::UnbindNoEffect { registered, .. } => {
            lang.pick(format!("Escribe hl.unbind(\"{registered}\")"), format!("Write hl.unbind(\"{registered}\")"))
        }
        Problem::UnbindNoMatch { defined_later: true, .. } => {
            lang.pick("Mueve el hl.unbind detrás del hl.bind.", "Move hl.unbind after hl.bind.").to_owned()
        }
        Problem::UnbindNoMatch { defined_later: false, .. } => {
            lang.pick("Corrige las teclas o borra la línea.", "Fix the keys or delete the line.").to_owned()
        }
        Problem::UnbindOtherSubmap { .. } => lang
            .pick(
                "Vuelve a definir después el atajo que querías conservar.",
                "Define the bind you wanted to keep again afterwards.",
            )
            .to_owned(),
        Problem::UnknownKey { suggestion: Some(key), .. } => lang.pick(format!("Usa {key}."), format!("Use {key}.")),
        Problem::MissingProgram { .. } => {
            lang.pick("Instala el programa o corrige su nombre.", "Install the program or fix its name.").to_owned()
        }
        Problem::LiveMismatch { .. } => lang
            .pick(
                "Si acabas de cambiar la configuración, recárgala con hyprctl reload.",
                "If you have just changed the configuration, reload it with hyprctl reload.",
            )
            .to_owned(),
        Problem::UnknownKey { suggestion: None, .. }
        | Problem::InvalidCombo { .. }
        | Problem::DuplicateCleaned
        | Problem::Unverifiable
        | Problem::FileLoadedTwice { .. }
        | Problem::ConfigError { .. }
        | Problem::LimitReached => return None,
    };
    Some(text)
}

pub fn failure(error: &Error, lang: Lang) -> String {
    match error {
        Error::LegacyOnly(path) => {
            let path = path.display();
            lang.pick(
                format!(
                    "Solo existe {path}, y Hyprland 0.57 eliminó ese formato.\n\
                     Pasa tu configuración a hyprland.lua con la guía oficial: https://hypr.land/news/26_lua/"
                ),
                format!(
                    "Only {path} exists, and Hyprland 0.57 removed that format.\n\
                     Move your configuration to hyprland.lua with the official guide: https://hypr.land/news/26_lua/"
                ),
            )
        }
        Error::NoConfig(path) => {
            let path = path.display();
            lang.pick(format!("No se encuentra hyprland.lua en {path}"), format!("There is no hyprland.lua in {path}"))
        }
        Error::Sandbox(detail) => lang.pick(
            format!("No se pudo aislar la configuración con bubblewrap, así que no se ejecutó nada: {detail}"),
            format!("The configuration could not be isolated with bubblewrap, so nothing was run: {detail}"),
        ),
        Error::Hyprctl(detail) => lang.pick(
            format!("No se pudo preguntar a Hyprland, así que solo se analizan los archivos: {detail}"),
            format!("Hyprland could not be asked, so only the files are checked: {detail}"),
        ),
    }
}

pub fn usage(error: &UsageError, lang: Lang) -> String {
    let problem = match error {
        UsageError::Unknown(what) => {
            lang.pick(format!("no entiendo \"{what}\""), format!("unknown argument \"{what}\""))
        }
        UsageError::Missing(what) => lang.pick(format!("falta el valor de {what}"), format!("{what} needs a value")),
    };
    format!("{problem}\n{}", lang.pick("Consulta hyprbind-doctor --help", "See hyprbind-doctor --help"))
}

pub fn wrong_combo(error: &ComboError, lang: Lang) -> String {
    let mut text = combo_error(error, lang);
    if let ComboError::UnknownKey(key) = error
        && let Some(right) = suggest_key(key)
    {
        text += &lang.pick(format!(". Se llama {right}"), format!(". It is called {right}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::Lang;

    #[test]
    fn first_non_empty_variable_decides_the_language() {
        let detect = |vars: &[(&str, &str)]| {
            Lang::detect(|name| vars.iter().find(|(n, _)| *n == name).map(|(_, v)| (*v).to_owned()))
        };
        assert_eq!(detect(&[("LANG", "es_ES.UTF-8")]), Lang::Es);
        assert_eq!(detect(&[("LC_ALL", ""), ("LANG", "es_MX.UTF-8")]), Lang::Es);
        assert_eq!(detect(&[("LC_ALL", "C"), ("LANG", "es_ES.UTF-8")]), Lang::En);
        assert_eq!(detect(&[]), Lang::En);
    }
}
