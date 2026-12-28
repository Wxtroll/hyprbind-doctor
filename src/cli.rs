//! Lectura de los argumentos.

use hyprbind_doctor::text::Lang;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Check,
    Explain(String),
    Free(String),
    Report,
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    pub command: Command,
    pub json: bool,
    pub config: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UsageError {
    Unknown(String),
    /// Falta el valor de una orden u opción.
    Missing(&'static str),
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Options, UsageError> {
    let mut args = args.into_iter();
    let (mut json, mut config, mut words) = (false, None, Vec::new());
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        match &*text {
            "-h" | "--help" => return Ok(Options { command: Command::Help, json, config }),
            "-V" | "--version" => return Ok(Options { command: Command::Version, json, config }),
            "--json" => json = true,
            "--config" => config = Some(args.next().ok_or(UsageError::Missing("--config"))?.into()),
            _ if text.starts_with("--config=") => config = Some(text["--config=".len()..].into()),
            _ if text.starts_with("--") => return Err(UsageError::Unknown(text.into_owned())),
            _ => words.push(text.into_owned()),
        }
    }

    let value = |name| if words.len() > 1 { Ok(words[1..].join(" ")) } else { Err(UsageError::Missing(name)) };
    let command = match words.first().map(String::as_str) {
        None => Command::Check,
        Some("explain") => Command::Explain(value("explain")?),
        Some("free") => Command::Free(value("free")?),
        Some("report") if words.len() == 1 => Command::Report,
        Some(first) => return Err(UsageError::Unknown(words.get(1).map_or(first, |w| w).to_owned())),
    };
    Ok(Options { command, json, config })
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

pub fn usage(error: &UsageError, lang: Lang) -> String {
    let problem = match error {
        UsageError::Unknown(what) => {
            lang.pick(format!("no entiendo \"{what}\""), format!("unknown argument \"{what}\""))
        }
        UsageError::Missing(what) => lang.pick(format!("falta el valor de {what}"), format!("{what} needs a value")),
    };
    format!("{problem}\n{}", lang.pick("Consulta hyprbind-doctor --help", "See hyprbind-doctor --help"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<Options, UsageError> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn options_can_go_anywhere() {
        let expected =
            Options { command: Command::Explain("SUPER + A".into()), json: true, config: Some("x.lua".into()) };
        assert_eq!(read(&["--json", "explain", "SUPER", "+", "A", "--config", "x.lua"]).unwrap(), expected);
        assert_eq!(read(&["explain", "SUPER + A", "--config=x.lua", "--json"]).unwrap(), expected);
    }

    #[test]
    fn mistakes_name_the_culprit() {
        assert_eq!(read(&["--nada"]).unwrap_err(), UsageError::Unknown("--nada".into()));
        assert_eq!(read(&["volar"]).unwrap_err(), UsageError::Unknown("volar".into()));
        assert_eq!(read(&["report", "x"]).unwrap_err(), UsageError::Unknown("x".into()));
        assert_eq!(read(&["free"]).unwrap_err(), UsageError::Missing("free"));
        assert_eq!(read(&["--config"]).unwrap_err(), UsageError::Missing("--config"));
    }
}
