//! Un análisis completo, de principio a fin: lo que comparten la terminal y la ventana.

use crate::output::{Context, Hyprland};
use crate::text::Lang;
use crate::{Error, Identity, Report, anonymize, check, find_config, live, program_exists, record};
use std::path::PathBuf;

#[derive(Debug)]
pub struct Analysis {
    pub report: Report,
    pub context: Context,
    /// Por qué no se pudo preguntar a Hyprland, si está abierto.
    pub no_answer: Option<Error>,
}

/// Analiza `config`, que tiene que existir, o la configuración del usuario.
pub fn analyze(config: Option<PathBuf>, lang: Lang) -> Result<Analysis, Error> {
    let home = std::env::var("HOME").unwrap_or_default();
    // Otro archivo no tiene por qué ser el que Hyprland cargó, así que no se compara.
    let compare = config.is_none();
    let config = config.map_or_else(|| find_config(&config_dir(&home)), Ok)?;
    let exe = std::env::current_exe().map_err(|e| Error::Sandbox(e.to_string()))?;
    let events = record(&config, &exe)?;
    let (running, live, no_answer) = match live() {
        Ok(live) => (live.is_some(), live, None),
        Err(error) => (true, None, Some(error)),
    };
    let binds = live.as_ref().filter(|_| compare).map(|l| l.binds.as_slice());
    let report = check(&events, binds, &program_exists);
    let hyprland = Hyprland { running, version: live.map(|l| l.version), matches: report.matches };
    let context = Context { lang, home, config: config.display().to_string(), hyprland };
    Ok(Analysis { report, context, no_answer })
}

/// Quita los datos personales de un análisis.
pub fn forum_report(report: Report, mut context: Context) -> (Report, Context) {
    let who = identity(context.home.clone());
    context.config = who.path(&context.config);
    (anonymize(report, &who), context)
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
