//! Presentación de un análisis: texto para personas y JSON para scripts.

use crate::text::{self, Lang};
use hyprbind_doctor::{Bind, Combo, Diagnostic, Loc, Origin, Problem, Report, Severity};
use serde::Serialize;
use std::fmt::Write;

/// Lo que hace falta para presentar un análisis, además de sus problemas.
pub struct Context {
    pub lang: Lang,
    /// Carpeta personal, que en el texto se muestra como `~`.
    pub home: String,
    pub config: String,
    pub hyprland: Hyprland,
}

#[derive(Serialize)]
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
    severity: &'static str,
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

fn place(loc: &Loc) -> String {
    format!("{}:{}", loc.file, loc.line)
}

fn location(origin: &Origin, lang: Lang) -> Option<Location> {
    let (first, rest) = origin.at.split_first()?;
    Some(Location {
        file: first.file.clone(),
        line: first.line,
        loaded_from: rest.iter().map(place).collect(),
        action: origin.action.as_ref().map(|a| text::action(a, lang)),
    })
}

fn bind_view(bind: &Bind, lang: Lang) -> BindView {
    BindView {
        combo: Combo::parse(&bind.keys).map_or_else(|_| bind.keys.clone(), |c| c.to_string()),
        submap: bind.submap.clone(),
        flags: bind.flags.clone(),
        action: text::action(&bind.action, lang),
        description: bind.desc.clone(),
        location: location(&Origin { at: bind.at.clone(), action: None }, lang),
    }
}

fn diagnostic_view(diagnostic: &Diagnostic, lang: Lang) -> DiagnosticView {
    DiagnosticView {
        code: diagnostic.code(),
        severity: match diagnostic.severity() {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        },
        combo: diagnostic.combo.clone(),
        submap: diagnostic.submap.clone(),
        message: text::message(diagnostic, lang),
        suggestion: text::suggestion(diagnostic, lang),
        locations: diagnostic.origins.iter().filter_map(|o| location(o, lang)).collect(),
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

/// Texto para la terminal. Quita los caracteres de la configuración que controlan la terminal
/// o que cambian el sentido de lectura, que harían ver algo distinto de lo que hay.
pub fn text(report: &Report, view: &View, context: &Context) -> String {
    let mut out = String::new();
    // Escribir en un `String` no puede fallar.
    let _ = match view {
        View::Check => check(&mut out, report, context),
        View::Explain(keys) => explain(&mut out, report, keys, context.lang),
        View::Free(modifiers, combos) => free(&mut out, report, modifiers, combos, context.lang),
    };
    if context.home.len() > 1 {
        out = out.replace(&format!("{}/", context.home.trim_end_matches('/')), "~/");
    }
    let deceptive = |c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    out.chars().filter(|&c| c == '\n' || !(c.is_control() || deceptive(c))).collect()
}

fn check(out: &mut String, report: &Report, context: &Context) -> std::fmt::Result {
    let lang = context.lang;
    let summary = Summary::new(report);
    writeln!(out, "{}", context.config)?;
    write!(
        out,
        "{} {}",
        summary.binds,
        if summary.binds == 1 { lang.pick("atajo", "bind") } else { lang.pick("atajos", "binds") }
    )?;
    let version = context.hyprland.version.as_deref().unwrap_or_default();
    match (context.hyprland.running, context.hyprland.matches) {
        (true, Some(true)) => {
            write!(out, "{} {version}", lang.pick(", los mismos que en Hyprland", ", the same as in Hyprland"))?;
        }
        (true, Some(false)) => {
            write!(out, "{} {version}", lang.pick(", distintos de los de Hyprland", ", not the same as in Hyprland"))?;
        }
        (true, None) => write!(out, "{}", lang.pick(", sin comparar con Hyprland", ", not compared with Hyprland"))?,
        (false, _) => write!(
            out,
            "{}",
            lang.pick(
                ". Hyprland está cerrado: solo se analizan los archivos",
                ". Hyprland is closed: only the files are checked"
            )
        )?,
    }
    writeln!(out)?;

    let (notes, problems): (Vec<_>, Vec<_>) = report.diagnostics.iter().partition(|d| d.severity() == Severity::Info);
    for diagnostic in problems {
        writeln!(out)?;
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
    write!(out, "{}  ", text::severity(diagnostic.severity(), lang))?;
    if !diagnostic.combo.is_empty() {
        write!(out, "{}", diagnostic.combo)?;
        if !diagnostic.submap.is_empty() {
            write!(out, " ({} \"{}\")", lang.pick("submapa", "submap"), diagnostic.submap)?;
        }
        write!(out, ": ")?;
    }
    writeln!(out, "{}", text::message(diagnostic, lang))?;
    for origin in &diagnostic.origins {
        origin_lines(out, &origin.at, origin.action.as_ref().map(|a| text::action(a, lang)).as_deref(), lang)?;
    }
    if let Some(suggestion) = text::suggestion(diagnostic, lang) {
        writeln!(out, "  → {suggestion}")?;
    }
    Ok(())
}

/// La línea implicada, lo que hace y quién la cargó.
fn origin_lines(out: &mut String, at: &[Loc], action: Option<&str>, lang: Lang) -> std::fmt::Result {
    let Some((first, rest)) = at.split_first() else { return Ok(()) };
    write!(out, "  {}", place(first))?;
    if let Some(action) = action {
        write!(out, "  {action}")?;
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
    for kind in [Problem::DuplicateCleaned, Problem::Unverifiable] {
        let same: Vec<_> = notes.iter().filter(|d| d.problem == kind).collect();
        let Some(first) = same.first() else { continue };
        writeln!(out, "\n{note}  {} ({})", text::message(first, lang), same.len())?;
        for diagnostic in same {
            writeln!(out, "  {}  {}", diagnostic.combo, places(diagnostic))?;
        }
    }
    for diagnostic in notes.iter().filter(|d| matches!(d.problem, Problem::FileLoadedTwice { .. })) {
        writeln!(out, "\n{note}  {}", text::message(diagnostic, lang))?;
        for origin in &diagnostic.origins {
            origin_lines(out, &origin.at, None, lang)?;
        }
    }
    Ok(())
}

fn explain(out: &mut String, report: &Report, keys: &str, lang: Lang) -> std::fmt::Result {
    let combo = Combo::parse(keys).map_or_else(|_| keys.to_owned(), |c| c.to_string());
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
        let submap = if bind.submap.is_empty() {
            None
        } else {
            Some(format!("{}: {}", lang.pick("submapa", "submap"), bind.submap))
        };
        let flags = (!bind.flags.is_empty()).then(|| bind.flags.join(", "));
        let conditions: Vec<_> = [submap, flags].into_iter().flatten().collect();
        writeln!(out)?;
        if !conditions.is_empty() {
            writeln!(out, "  [{}]", conditions.join("; "))?;
        }
        if !bind.desc.is_empty() {
            writeln!(out, "  {}", bind.desc)?;
        }
        origin_lines(out, &bind.at, Some(&text::action(&bind.action, lang)), lang)?;
    }
    let repeated =
        report.diagnostics.iter().any(|d| matches!(d.problem, Problem::Duplicate { .. } | Problem::Conflict));
    if report.binds.len() > 1 && !repeated {
        let text = lang.pick(
            "Se repite en condiciones distintas, así que no es un problema.",
            "It is repeated under different conditions, so it is not a problem.",
        );
        writeln!(out, "\n{text}")?;
    }
    for diagnostic in &report.diagnostics {
        writeln!(out)?;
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
        writeln!(out)?;
        problem(out, diagnostic, lang)?;
    }
    Ok(())
}
