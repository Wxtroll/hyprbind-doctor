//! Terminal de HyprBind Doctor: lee los argumentos, llama al motor y presenta el resultado.

mod cli;
mod output;
mod text;

use cli::{Command, UsageError};
use hyprbind_doctor::{
    Combo, ComboError, Error, INSIDE, Identity, Report, Severity, anonymize, check, explain, find_config, free, live,
    program_exists, record, run_inside, suggest_key,
};
use output::{Context, Hyprland, View};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use text::Lang;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [first, config] = args.as_slice()
        && first == INSIDE
    {
        return match run_inside(&config.to_string_lossy()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }

    let lang = Lang::detect(|name| std::env::var(name).ok());
    match run(args, lang) {
        Ok((output, code)) => {
            // Si quien lee la salida la cierra antes, no hay nada que avisar.
            let _ = std::io::stdout().write_all(output.as_bytes());
            ExitCode::from(code)
        }
        Err(message) => {
            eprintln!("hyprbind-doctor: {message}");
            ExitCode::from(2)
        }
    }
}

/// Devuelve lo que hay que mostrar y el código de salida, o el motivo por el que no se pudo analizar.
fn run(args: Vec<std::ffi::OsString>, lang: Lang) -> Result<(String, u8), String> {
    let options = cli::parse(args).map_err(|e| usage(&e, lang))?;
    match options.command {
        Command::Help => return Ok((text::help(lang).to_owned(), 0)),
        Command::Version => return Ok((concat!("hyprbind-doctor ", env!("CARGO_PKG_VERSION"), "\n").to_owned(), 0)),
        _ => {}
    }

    let failure = |e: Error| text::failure(&e, lang);
    let home = std::env::var("HOME").unwrap_or_default();
    // Otro archivo no tiene por qué ser el que Hyprland cargó, así que no se compara.
    let compare = options.config.is_none();
    let config = match options.config {
        Some(path) if path.is_file() => path,
        Some(path) => {
            return Err(lang.pick("No existe el archivo ", "No such file: ").to_owned() + &path.to_string_lossy());
        }
        None => find_config(&config_dir(&home)).map_err(failure)?,
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let events = record(&config, &exe).map_err(failure)?;
    let (running, live) = match live() {
        Ok(live) => (live.is_some(), live),
        Err(error) => {
            eprintln!("hyprbind-doctor: {}", text::failure(&error, lang));
            (true, None)
        }
    };
    let binds = live.as_ref().filter(|_| compare).map(|l| l.binds.as_slice());
    let mut report = check(&events, binds, &program_exists);

    let mut context = Context {
        lang,
        home: home.clone(),
        config: config.display().to_string(),
        hyprland: Hyprland { running, version: live.as_ref().map(|l| l.version.clone()), matches: report.matches },
    };
    let view = match &options.command {
        Command::Explain(keys) => {
            report = explain(report, keys);
            if let Err(error) = Combo::parse(keys)
                && report.diagnostics.is_empty()
            {
                return Err(wrong_combo(&error, lang));
            }
            View::Explain(keys)
        }
        Command::Free(modifiers) => {
            let combos = free(&report.binds, modifiers).ok_or_else(|| {
                lang.pick(
                    "free espera solo modificadores, por ejemplo: free \"SUPER + SHIFT\"",
                    "free expects only modifiers, for example: free \"SUPER + SHIFT\"",
                )
            })?;
            report.diagnostics.retain(|d| d.problem.is_incomplete());
            View::Free(modifiers, combos)
        }
        _ => View::Check,
    };
    let mut header = String::new();
    if options.command == Command::Report {
        let who = identity(home);
        context.config = who.path(&context.config);
        report = anonymize(report, &who);
        header = concat!("hyprbind-doctor ", env!("CARGO_PKG_VERSION"), "\n").to_owned();
        eprintln!("{}", lang.pick("Repasa el informe antes de publicarlo.", "Read the report before you publish it."));
    }

    let code = exit_code(&report);
    let output = if options.json {
        output::json(&report, &view, &context).map_err(|e| e.to_string())?
    } else {
        header + &output::text(&report, &view, &context)
    };
    Ok((output, code))
}

/// Quién usa la app. Sin la variable `USER`, vale el nombre de su carpeta personal.
fn identity(home: String) -> Identity {
    let user = std::env::var("USER").ok().filter(|user| !user.is_empty());
    let user = user.unwrap_or_else(|| home.rsplit('/').next().unwrap_or_default().to_owned());
    Identity { home, user }
}

fn config_dir(home: &str) -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    base.unwrap_or_else(|| PathBuf::from(home).join(".config")).join("hypr")
}

fn exit_code(report: &Report) -> u8 {
    if report.diagnostics.iter().any(|d| d.problem.is_incomplete()) {
        2
    } else if report.diagnostics.iter().all(|d| d.severity() == Severity::Info) {
        0
    } else {
        1
    }
}

fn usage(error: &UsageError, lang: Lang) -> String {
    let problem = match error {
        UsageError::Unknown(what) => {
            lang.pick(format!("no entiendo \"{what}\""), format!("unknown argument \"{what}\""))
        }
        UsageError::Missing(what) => lang.pick(format!("falta el valor de {what}"), format!("{what} needs a value")),
    };
    format!("{problem}\n{}", lang.pick("Consulta hyprbind-doctor --help", "See hyprbind-doctor --help"))
}

fn wrong_combo(error: &ComboError, lang: Lang) -> String {
    let mut text = text::combo_error(error, lang);
    if let ComboError::UnknownKey(key) = error
        && let Some(right) = suggest_key(key)
    {
        text += &lang.pick(format!(". Se llama {right}"), format!(". It is called {right}"));
    }
    text
}
