//! Terminal de HyprBind Doctor: lee los argumentos, llama al motor y presenta el resultado.

mod cli;

use cli::Command;
use hyprbind_doctor::output::{self, VERSION, View};
use hyprbind_doctor::text::{self, Lang};
use hyprbind_doctor::{Analysis, Report, Severity, analyze, explain, forum_report, free, run_inside};
use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = run_inside(&args) {
        return code;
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
    let options = cli::parse(args).map_err(|e| cli::usage(&e, lang))?;
    match options.command {
        Command::Help => return Ok((cli::help(lang).to_owned(), 0)),
        Command::Version => return Ok((VERSION.to_owned(), 0)),
        _ => {}
    }

    if let Some(path) = options.config.as_ref().filter(|path| !path.is_file()) {
        return Err(lang.pick("No existe el archivo ", "No such file: ").to_owned() + &path.to_string_lossy());
    }
    let Analysis { mut report, mut context, no_answer } =
        analyze(options.config, lang).map_err(|e| text::failure(&e, lang))?;
    if let Some(error) = &no_answer {
        eprintln!("hyprbind-doctor: {}", text::failure(error, lang));
    }

    let mut header = "";
    let view = match &options.command {
        Command::Explain(keys) => {
            report = explain(report, keys).map_err(|e| text::wrong_combo(&e, lang))?;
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
        Command::Report => {
            (report, context) = forum_report(report, context);
            header = VERSION;
            eprintln!(
                "{}",
                lang.pick("Repasa el informe antes de publicarlo.", "Read the report before you publish it.")
            );
            View::Check
        }
        _ => View::Check,
    };

    let code = exit_code(&report);
    let output = if options.json {
        output::json(&report, &view, &context).map_err(|e| e.to_string())?
    } else {
        header.to_owned() + &output::text(&report, &view, &context)
    };
    Ok((output, code))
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
