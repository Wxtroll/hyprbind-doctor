//! Presentación de un análisis: texto para personas y JSON para scripts.

use crate::text::{self, Lang};
use crate::{Action, Bind, Combo, Diagnostic, Loc, Problem, Report, Severity};
use serde::Serialize;
use std::fmt::Write;

/// Encabeza el informe para foros.
pub const VERSION: &str = concat!("hyprbind-doctor ", env!("CARGO_PKG_VERSION"), "\n");

/// Lo que hace falta para presentar un análisis, además de sus problemas.
#[derive(Debug, Clone)]
pub struct Context {
    pub lang: Lang,
    /// Carpeta personal, que en el texto se muestra como `~`.
    pub home: String,
    pub config: String,
    pub hyprland: Hyprland,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hyprland {
    pub running: bool,
    pub version: Option<String>,
    pub matches: Option<bool>,
}

/// Qué parte del análisis se pidió.
pub enum View<'a> {
    Check,
    Explain(&'a str),
    Free(&'a str, Vec<Combo>),
}

#[derive(Serialize)]
struct Document<'a> {
    schema: u32,
    config: &'a str,
    hyprland: &'a Hyprland,
    summary: Summary,
    #[serde(skip_serializing_if = "Option::is_none")]
    binds: Option<Vec<BindView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    free: Option<Vec<String>>,
    diagnostics: Vec<DiagnosticView>,
}

#[derive(Serialize)]
struct Summary {
    binds: usize,
    errors: usize,
    warnings: usize,
    info: usize,
}

impl Summary {
    fn new(report: &Report) -> Self {
        let count = |severity| report.diagnostics.iter().filter(|d| d.severity() == severity).count();
        Self {
            binds: report.binds.len(),
            errors: count(Severity::Error),
            warnings: count(Severity::Warning),
            info: count(Severity::Info),
        }
    }
}

#[derive(Serialize)]
struct BindView {
    combo: String,
    submap: String,
    flags: Vec<String>,
    action: String,
    description: String,
    #[serde(flatten)]
    location: Option<Location>,
}

#[derive(Serialize)]
struct DiagnosticView {
    code: &'static str,
    severity: Severity,
    combo: String,
    submap: String,
    message: String,
    suggestion: Option<String>,
    locations: Vec<Location>,
}

#[derive(Serialize)]
struct Location {
    file: String,
    line: i64,
    loaded_from: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<String>,
}

/// La combinación escrita siempre igual, o el texto original si no es válida.
fn normalized(keys: &str) -> String {
    Combo::parse(keys).map_or_else(|_| keys.to_owned(), |c| c.to_string())
}

fn place(loc: &Loc) -> String {
    format!("{}:{}", loc.file, loc.line)
}

fn location(at: &[Loc], action: Option<&Action>, lang: Lang) -> Option<Location> {
    let (first, rest) = at.split_first()?;
    Some(Location {
        file: first.file.clone(),
        line: first.line,
        loaded_from: rest.iter().map(place).collect(),
        action: action.map(|a| text::action(a, lang)),
    })
}

fn bind_view(bind: &Bind, lang: Lang) -> BindView {
    BindView {
        combo: normalized(&bind.keys),
        submap: bind.submap.clone(),
        flags: bind.flags.clone(),
        action: text::action(&bind.action, lang),
        description: bind.desc.clone(),
        location: location(&bind.at, None, lang),
    }
}

fn diagnostic_view(diagnostic: &Diagnostic, lang: Lang) -> DiagnosticView {
    DiagnosticView {
        code: diagnostic.code(),
        severity: diagnostic.severity(),
        combo: diagnostic.combo.clone(),
        submap: diagnostic.submap.clone(),
        message: text::message(diagnostic, lang),
        suggestion: text::suggestion(diagnostic, lang),
        locations: diagnostic.origins.iter().filter_map(|o| location(&o.at, o.action.as_ref(), lang)).collect(),
    }
}

pub fn json(report: &Report, view: &View, context: &Context) -> serde_json::Result<String> {
    let lang = context.lang;
    let diagnostics = report.diagnostics.iter().map(|d| diagnostic_view(d, lang)).collect();
    let binds = || report.binds.iter().map(|b| bind_view(b, lang)).collect();
    let (binds, free) = match view {
        View::Check => (None, None),
        View::Explain(_) => (Some(binds()), None),
        View::Free(_, combos) => (None, Some(combos.iter().map(Combo::to_string).collect())),
    };
    let document = Document {
        schema: 1,
        config: &context.config,
        hyprland: &context.hyprland,
        summary: Summary::new(report),
        binds,
        free,
        diagnostics,
    };
    serde_json::to_string_pretty(&document).map(|json| json + "\n")
}

/// Quita los caracteres de la configuración que controlan la terminal o que cambian el sentido
/// de lectura, que harían ver algo distinto de lo que hay. Acorta la carpeta personal a `~`.
pub fn tidy(text: &str, home: &str) -> String {
    let short =
        if home.len() > 1 { text.replace(&format!("{}/", home.trim_end_matches('/')), "~/") } else { text.to_owned() };
    let deceptive = |c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    short.chars().filter(|&c| c == '\n' || !(c.is_control() || deceptive(c))).collect()
}

/// Texto para la terminal.
pub fn text(report: &Report, view: &View, context: &Context) -> String {
    let mut out = String::new();
    // Escribir en un `String` no puede fallar.
    let _ = match view {
        View::Check => check(&mut out, report, context),
        View::Explain(keys) => explain(&mut out, report, keys, context.lang),
        View::Free(modifiers, combos) => free(&mut out, report, modifiers, combos, context.lang),
    };
    tidy(&out, &context.home)
}

/// Cuántos atajos hay y si coinciden con los de Hyprland.
pub fn overview(report: &Report, context: &Context) -> String {
    let lang = context.lang;
    let binds = if report.binds.len() == 1 { lang.pick("atajo", "bind") } else { lang.pick("atajos", "binds") };
    let hyprland = &context.hyprland;
    let compared = match hyprland.matches {
        Some(true) => lang.pick(", los mismos que en Hyprland ", ", the same as in Hyprland "),
        Some(false) => lang.pick(", distintos de los de Hyprland ", ", not the same as in Hyprland "),
        None if hyprland.running => lang.pick(", sin comparar con Hyprland", ", not compared with Hyprland"),
        None => lang.pick(
            ". Hyprland está cerrado: solo se analizan los archivos",
            ". Hyprland is closed: only the files are checked",
        ),
    };
    let version = hyprland.version.as_deref().filter(|_| hyprland.matches.is_some()).unwrap_or_default();
    format!("{} {binds}{compared}{version}", report.binds.len())
}

fn check(out: &mut String, report: &Report, context: &Context) -> std::fmt::Result {
    let lang = context.lang;
    let summary = Summary::new(report);
    writeln!(out, "{}", context.config)?;
    writeln!(out, "{}", overview(report, context))?;

    let (notes, problems): (Vec<_>, Vec<_>) = report.diagnostics.iter().partition(|d| d.severity() == Severity::Info);
    for diagnostic in problems {
        problem(out, diagnostic, lang)?;
    }
    note_lists(out, &notes, lang)?;

    writeln!(out)?;
    match summary.errors + summary.warnings {
        0 => writeln!(out, "{}", lang.pick("Sin errores ni avisos.", "No errors or warnings.")),
        _ => writeln!(
            out,
            "{}: {}, {}: {}",
            lang.pick("Errores", "Errors"),
            summary.errors,
            lang.pick("avisos", "warnings"),
            summary.warnings
        ),
    }
}

fn problem(out: &mut String, diagnostic: &Diagnostic, lang: Lang) -> std::fmt::Result {
    write!(out, "\n{}  ", text::severity(diagnostic.severity(), lang))?;
    if !diagnostic.combo.is_empty() {
        write!(out, "{}", diagnostic.combo)?;
        if !diagnostic.submap.is_empty() {
            write!(out, " ({} \"{}\")", lang.pick("submapa", "submap"), diagnostic.submap)?;
        }
        write!(out, ": ")?;
    }
    writeln!(out, "{}", text::message(diagnostic, lang))?;
    for origin in &diagnostic.origins {
        origin_lines(out, &origin.at, origin.action.as_ref(), lang)?;
    }
    if let Some(suggestion) = text::suggestion(diagnostic, lang) {
        writeln!(out, "  → {suggestion}")?;
    }
    Ok(())
}

/// La línea implicada, lo que hace y quién la cargó.
fn origin_lines(out: &mut String, at: &[Loc], action: Option<&Action>, lang: Lang) -> std::fmt::Result {
    let Some((first, rest)) = at.split_first() else { return Ok(()) };
    write!(out, "  {}", place(first))?;
    if let Some(action) = action {
        write!(out, "  {}", text::action(action, lang))?;
    }
    writeln!(out)?;
    if !rest.is_empty() {
        let chain: Vec<_> = rest.iter().map(place).collect();
        writeln!(out, "    ({} {})", lang.pick("cargado desde", "loaded from"), chain.join(" ← "))?;
    }
    Ok(())
}

/// Las notas del mismo tipo van juntas, con una línea por combinación.
fn note_lists(out: &mut String, notes: &[&Diagnostic], lang: Lang) -> std::fmt::Result {
    let note = text::severity(Severity::Info, lang);
    let places = |d: &Diagnostic| {
        let mut places: Vec<_> = d.origins.iter().filter_map(|o| o.at.first()).map(place).collect();
        places.dedup(); // el mismo atajo, cargado varias veces
        places.join(" → ")
    };
    let grouped = [Problem::DuplicateCleaned, Problem::Unverifiable];
    for kind in &grouped {
        let same: Vec<_> = notes.iter().filter(|d| d.problem == *kind).collect();
        let Some(first) = same.first() else { continue };
        writeln!(out, "\n{note}  {} ({})", text::message(first, lang), same.len())?;
        for diagnostic in same {
            writeln!(out, "  {}  {}", diagnostic.combo, places(diagnostic))?;
        }
    }
    for diagnostic in notes.iter().filter(|d| !grouped.contains(&d.problem)) {
        problem(out, diagnostic, lang)?;
    }
    Ok(())
}

fn explain(out: &mut String, report: &Report, keys: &str, lang: Lang) -> std::fmt::Result {
    let combo = normalized(keys);
    if report.binds.is_empty() {
        writeln!(
            out,
            "{combo} {}",
            lang.pick("no está asignada en tu configuración.", "is not used in your configuration.")
        )?;
    } else {
        writeln!(out, "{combo}")?;
    }
    for bind in &report.binds {
        let submap = (!bind.submap.is_empty()).then(|| format!("{}: {}", lang.pick("submapa", "submap"), bind.submap));
        let flags = (!bind.flags.is_empty()).then(|| bind.flags.join(", "));
        let conditions: Vec<_> = [submap, flags].into_iter().flatten().collect();
        writeln!(out)?;
        if !conditions.is_empty() {
            writeln!(out, "  [{}]", conditions.join("; "))?;
        }
        if !bind.desc.is_empty() {
            writeln!(out, "  {}", bind.desc)?;
        }
        origin_lines(out, &bind.at, Some(&bind.action), lang)?;
    }
    let repeated =
        report.diagnostics.iter().any(|d| matches!(d.problem, Problem::Duplicate { .. } | Problem::Conflict));
    if report.binds.len() > 1 && !repeated {
        writeln!(out, "\n{}", text::harmless_repetition(lang))?;
    }
    for diagnostic in &report.diagnostics {
        problem(out, diagnostic, lang)?;
    }
    Ok(())
}

fn free(out: &mut String, report: &Report, modifiers: &str, combos: &[Combo], lang: Lang) -> std::fmt::Result {
    let keys: Vec<_> = combos.iter().map(Combo::key).collect();
    writeln!(out, "{} {modifiers}:", lang.pick("Teclas libres con", "Unused keys with"))?;
    for line in keys.chunks(12) {
        writeln!(out, "  {}", line.join(" "))?;
    }
    let warning = lang.pick(
        "Según tus atajos de Hyprland. Algunas aplicaciones podrían usarlas por su cuenta.",
        "According to your Hyprland binds. Some applications could use them on their own.",
    );
    writeln!(out, "\n{warning}")?;
    for diagnostic in &report.diagnostics {
        problem(out, diagnostic, lang)?;
    }
    Ok(())
}
