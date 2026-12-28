//! Lectura de los argumentos.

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
