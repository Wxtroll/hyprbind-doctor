//! Clasificación de los problemas, según la tabla de `SPEC.md`.

use crate::combo::{Combo, ComboError, suggest_key};
use crate::command::program;
use crate::{Action, Bind, Event, LiveBind, Loc};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Mismas teclas, condiciones y acción. `reloaded` es el archivo cargado varias veces que lo causa.
    Duplicate {
        confirmed: bool,
        reloaded: Option<String>,
    },
    /// Mismas teclas y condiciones, con acciones distintas o que no se pueden comparar.
    Conflict,
    /// Repetido, pero la función que sustituye a `hl.bind` quitó el anterior.
    DuplicateCleaned,
    UnbindNoEffect {
        written: String,
        registered: String,
    },
    UnbindNoMatch {
        written: String,
        defined_later: bool,
    },
    UnbindOtherSubmap {
        submaps: Vec<String>,
    },
    UnknownKey {
        key: String,
        suggestion: Option<&'static str>,
    },
    /// Hyprland rechaza la combinación por otro motivo.
    InvalidCombo {
        reason: ComboError,
    },
    MissingProgram {
        program: String,
    },
    /// Función Lua, o comando que solo la shell puede interpretar.
    Unverifiable,
    FileLoadedTwice {
        file: String,
        times: usize,
    },
    LiveMismatch {
        only_files: usize,
        only_live: usize,
    },
    ConfigError {
        message: String,
    },
    /// Se agotó el tiempo, la memoria o el tamaño de salida.
    LimitReached,
}

impl Problem {
    /// Si la configuración no se leyó entera, así que el resto del análisis puede estar incompleto.
    pub fn is_incomplete(&self) -> bool {
        matches!(self, Self::ConfigError { .. } | Self::LimitReached)
    }
}

/// Un lugar implicado en un problema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// La línea, seguida de quién la cargó o llamó.
    pub at: Vec<Loc>,
    /// Lo que hace el atajo de esa línea, si es un atajo.
    pub action: Option<Action>,
}

impl From<&Bind> for Origin {
    fn from(bind: &Bind) -> Self {
        Self { at: bind.at.clone(), action: Some(bind.action.clone()) }
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub problem: Problem,
    pub combo: String,
    pub submap: String,
    pub origins: Vec<Origin>,
}

impl Diagnostic {
    /// Nombre estable, para scripts.
    pub fn code(&self) -> &'static str {
        match self.problem {
            Problem::Duplicate { .. } => "duplicate",
            Problem::Conflict => "conflict",
            Problem::DuplicateCleaned => "duplicate-cleaned",
            Problem::UnbindNoEffect { .. } => "unbind-no-effect",
            Problem::UnbindNoMatch { .. } => "unbind-no-match",
            Problem::UnbindOtherSubmap { .. } => "unbind-other-submap",
            Problem::UnknownKey { .. } => "unknown-key",
            Problem::InvalidCombo { .. } => "invalid-combo",
            Problem::MissingProgram { .. } => "missing-program",
            Problem::Unverifiable => "unverifiable",
            Problem::FileLoadedTwice { .. } => "file-loaded-twice",
            Problem::LiveMismatch { .. } => "live-mismatch",
            Problem::ConfigError { .. } => "config-error",
            Problem::LimitReached => "limit-reached",
        }
    }

    pub fn severity(&self) -> Severity {
        match self.problem {
            Problem::Duplicate { confirmed: true, .. }
            | Problem::UnbindNoEffect { .. }
            | Problem::UnknownKey { .. }
            | Problem::InvalidCombo { .. }
            | Problem::ConfigError { .. }
            | Problem::LimitReached => Severity::Error,
            Problem::Duplicate { confirmed: false, .. }
            | Problem::Conflict
            | Problem::UnbindNoMatch { .. }
            | Problem::UnbindOtherSubmap { .. }
            | Problem::MissingProgram { .. }
            | Problem::LiveMismatch { .. } => Severity::Warning,
            Problem::DuplicateCleaned | Problem::Unverifiable | Problem::FileLoadedTwice { .. } => Severity::Info,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    /// Atajos activos al terminar de cargar la configuración.
    pub binds: Vec<Bind>,
    /// Si coinciden con los de Hyprland. `None` si está cerrado o la configuración no se leyó entera.
    pub matches: Option<bool>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Un atajo activo con su combinación ya normalizada.
struct Active<'a> {
    bind: &'a Bind,
    combo: Combo,
}

impl Active<'_> {
    /// Misma combinación en las mismas condiciones: se ejecutarían a la vez.
    fn collides(&self, other: &Self) -> bool {
        self.combo == other.combo
            && self.bind.submap == other.bind.submap
            && self.bind.flags == other.bind.flags
            && self.bind.device == other.bind.device
    }

    fn report(&self, problem: Problem, origins: Vec<Origin>) -> Diagnostic {
        Diagnostic { problem, combo: self.combo.to_string(), submap: self.bind.submap.clone(), origins }
    }
}

/// Clasifica lo que hizo la configuración.
///
/// `live` son los atajos cargados en Hyprland, o `None` si está cerrado.
/// `exists` dice si un programa se puede ejecutar.
pub fn check(events: &[Event], live: Option<&[LiveBind]>, exists: &dyn Fn(&str) -> bool) -> Report {
    let mut diagnostics = Vec::new();
    let active = replay(events, &mut diagnostics);

    let mut loaded = live_counts(live.unwrap_or_default());
    let reloads = reloads(events);
    repeated_binds(&reloads, &active, &loaded, &mut diagnostics);
    programs(&active, exists, &mut diagnostics);
    repeated_files(events, &reloads, &mut diagnostics);

    let complete = !diagnostics.iter().any(|d| d.problem.is_incomplete());
    let matches = (live.is_some() && complete).then(|| {
        let mut only_files = 0;
        for a in &active {
            match loaded.get_mut(&LiveBind::expected(a.bind, &a.combo)) {
                Some(count) if *count > 0 => *count -= 1,
                _ => only_files += 1,
            }
        }
        let only_live = loaded.values().sum();
        let same = only_files == 0 && only_live == 0;
        if !same {
            diagnostics.push(general(Problem::LiveMismatch { only_files, only_live }, Vec::new()));
        }
        same
    });

    diagnostics.sort_by_key(Diagnostic::severity); // estable: conserva el orden de carga
    Report { binds: active.into_iter().map(|a| a.bind.clone()).collect(), matches, diagnostics }
}

/// Un problema que no es de una combinación concreta.
fn general(problem: Problem, origins: Vec<Origin>) -> Diagnostic {
    Diagnostic { problem, combo: String::new(), submap: String::new(), origins }
}

/// Sigue los `bind` y `unbind` en orden y devuelve los atajos que quedan activos.
fn replay<'a>(events: &'a [Event], diagnostics: &mut Vec<Diagnostic>) -> Vec<Active<'a>> {
    let mut active: Vec<Active> = Vec::new();
    // Atajos que un envoltorio acaba de quitar para poner otro en su lugar.
    let mut replaced: Vec<Active> = Vec::new();
    let mut finished = false;

    for (i, event) in events.iter().enumerate() {
        match event {
            Event::Bind(bind) => {
                // El simulador solo deja pasar combinaciones válidas.
                let Ok(combo) = Combo::parse(&bind.keys) else { continue };
                let new = Active { bind, combo };
                if let Some(old) = replaced.drain(..).find(|old| old.collides(&new)) {
                    cleaned(&old, &new, diagnostics);
                }
                active.push(new);
            }
            Event::Rejected { keys, at } => diagnostics.extend(rejected(keys, at)),
            Event::Unbind { keys, submap, handle, wrapped, at } => {
                let reached = |a: &mut Active| match handle {
                    Some(id) => a.bind.id == *id,
                    None => keys == "all" || same_text(keys, &a.bind.keys),
                };
                let gone: Vec<_> = active.extract_if(.., reached).collect();
                if handle.is_none() && keys != "all" {
                    let problem = if gone.is_empty() {
                        (!wrapped).then(|| no_effect(keys, at, &active, &events[i..]))
                    } else {
                        other_submaps(submap, *wrapped, at, &gone)
                    };
                    diagnostics.extend(problem);
                }
                replaced = if *wrapped { gone } else { Vec::new() };
            }
            Event::Error { msg, at } => {
                diagnostics.push(general(Problem::ConfigError { message: msg.clone() }, trace(at)));
            }
            Event::Timeout { at } => {
                diagnostics.push(general(Problem::LimitReached, trace(at)));
                finished = true;
            }
            Event::End => finished = true,
            Event::File { .. } | Event::Blocked { .. } => {}
        }
    }
    if !finished {
        diagnostics.push(general(Problem::LimitReached, Vec::new()));
    }
    active
}

fn trace(at: &[Loc]) -> Vec<Origin> {
    if at.is_empty() { Vec::new() } else { vec![Origin { at: at.to_vec(), action: None }] }
}

/// Anota que `new` sustituyó a `old`. Las sustituciones encadenadas van juntas.
fn cleaned(old: &Active, new: &Active, diagnostics: &mut Vec<Diagnostic>) {
    let previous = diagnostics.iter_mut().find(|d| {
        d.problem == Problem::DuplicateCleaned
            && d.submap == old.bind.submap
            && d.origins.last().is_some_and(|o| o.at == old.bind.at)
            && Combo::parse(&d.combo).is_ok_and(|c| c == old.combo)
    });
    match previous {
        Some(d) => d.origins.push(new.bind.into()),
        None => diagnostics.push(old.report(Problem::DuplicateCleaned, vec![old.bind.into(), new.bind.into()])),
    }
}

/// Explica por qué Hyprland rechaza una combinación, o `None` si en realidad es válida.
fn rejected(keys: &str, at: &[Loc]) -> Option<Diagnostic> {
    let problem = match Combo::parse(keys) {
        Err(ComboError::UnknownKey(key)) => Problem::UnknownKey { suggestion: suggest_key(&key), key },
        Err(reason) => Problem::InvalidCombo { reason },
        Ok(_) => return None,
    };
    Some(Diagnostic { problem, combo: keys.to_owned(), submap: String::new(), origins: trace(at) })
}

/// Hyprland no interpreta lo que recibe `unbind`: compara el texto sin espacios ni mayúsculas.
fn same_text(a: &str, b: &str) -> bool {
    let plain = |text: &str| text.replace(|c: char| c.is_ascii_whitespace(), "").to_ascii_lowercase();
    plain(a) == plain(b)
}

/// Explica un `unbind` que no quitó nada.
fn no_effect(keys: &str, at: &[Loc], active: &[Active], later: &[Event]) -> Diagnostic {
    let wanted = Combo::parse_lenient(keys);
    let written = keys.to_owned();
    let mut origins = trace(at);
    let problem = match active.iter().find(|a| Some(&a.combo) == wanted.as_ref()) {
        Some(a) => {
            origins.push(a.bind.into());
            Problem::UnbindNoEffect { written, registered: a.bind.keys.clone() }
        }
        None => {
            let same = |e: &Event| matches!(e, Event::Bind(b) if Combo::parse(&b.keys).ok() == wanted);
            Problem::UnbindNoMatch { written, defined_later: wanted.is_some() && later.iter().any(same) }
        }
    };
    let combo = wanted.map_or_else(|| keys.to_owned(), |c| c.to_string());
    Diagnostic { problem, combo, submap: String::new(), origins }
}

/// Avisa si un `unbind` alcanzó submapas que probablemente no se querían tocar.
/// Si solo quitó atajos de un submapa ajeno, se entiende que era lo que se buscaba,
/// salvo que lo hiciera un envoltorio, que solo pretende sustituir el atajo actual.
fn other_submaps(submap: &str, wrapped: bool, at: &[Loc], gone: &[Active]) -> Option<Diagnostic> {
    let mut submaps: Vec<String> = gone.iter().map(|a| a.bind.submap.clone()).filter(|s| s != submap).collect();
    submaps.dedup();
    let here = gone.iter().any(|a| a.bind.submap == submap);
    if submaps.is_empty() || !(here || wrapped || submaps.len() > 1) {
        return None;
    }
    let combo = gone[0].combo.to_string();
    let mut origins = trace(at);
    origins.extend(gone.iter().filter(|a| a.bind.submap != submap).map(|a| Origin::from(a.bind)));
    Some(Diagnostic { problem: Problem::UnbindOtherSubmap { submaps }, combo, submap: submap.to_owned(), origins })
}

fn live_counts(live: &[LiveBind]) -> HashMap<LiveBind, usize> {
    let mut counts = HashMap::new();
    for bind in live {
        *counts.entry(bind.clone().normalized()).or_default() += 1;
    }
    counts
}

type Reload<'a> = (&'a str, Vec<&'a Vec<Loc>>);

/// Archivos cargados más de una vez, con el origen de cada carga.
fn reloads(events: &[Event]) -> Vec<Reload<'_>> {
    let mut files: Vec<Reload> = Vec::new();
    for event in events {
        let Event::File { path, at } = event else { continue };
        match files.iter_mut().find(|(file, _)| file == path) {
            Some((_, loads)) => loads.push(at),
            None => files.push((path, vec![at])),
        }
    }
    files.retain(|(_, loads)| loads.len() > 1);
    files
}

/// Atajos activos que se ejecutarían a la vez.
fn repeated_binds(
    reloads: &[Reload],
    active: &[Active],
    loaded: &HashMap<LiveBind, usize>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for group in groups(active.iter().collect(), Active::collides) {
        let origins = |binds: &[&Active]| binds.iter().map(|a| Origin::from(a.bind)).collect::<Vec<_>>();
        let by_action = groups(group.clone(), |a, b| a.bind.action == b.bind.action);
        for same in by_action.iter().filter(|same| same.len() > 1) {
            let first = same[0];
            let times = loaded.get(&LiveBind::expected(first.bind, &first.combo)).copied().unwrap_or(0);
            let line = first.bind.at.first();
            let same_line = same[1..].iter().any(|a| a.bind.at.first() == line);
            let reloaded = line
                .filter(|loc| same_line && reloads.iter().any(|(file, _)| *file == loc.file))
                .map(|loc| loc.file.clone());
            let problem = Problem::Duplicate { confirmed: times >= same.len(), reloaded };
            diagnostics.push(first.report(problem, origins(same)));
        }
        if by_action.len() > 1 {
            diagnostics.push(group[0].report(Problem::Conflict, origins(&group)));
        }
    }
}

/// Agrupa elementos equivalentes, conservando el orden.
fn groups<'a, 'b>(
    items: Vec<&'b Active<'a>>,
    same: impl Fn(&Active<'a>, &Active<'a>) -> bool,
) -> Vec<Vec<&'b Active<'a>>> {
    let mut groups: Vec<Vec<&Active>> = Vec::new();
    for item in items {
        match groups.iter_mut().find(|g| same(g[0], item)) {
            Some(group) => group.push(item),
            None => groups.push(vec![item]),
        }
    }
    groups
}

fn programs(active: &[Active], exists: &dyn Fn(&str) -> bool, diagnostics: &mut Vec<Diagnostic>) {
    for a in active {
        let problem = match a.bind.action.command().map(program) {
            Some(Some(name)) if exists(name) => continue,
            Some(Some(name)) => Problem::MissingProgram { program: name.to_owned() },
            Some(None) => Problem::Unverifiable,
            None if a.bind.action.kind == "function" => Problem::Unverifiable,
            None => continue,
        };
        diagnostics.push(a.report(problem, vec![a.bind.into()]));
    }
}

/// Archivos con atajos que se cargaron varias veces.
fn repeated_files(events: &[Event], reloads: &[Reload], diagnostics: &mut Vec<Diagnostic>) {
    for (file, loads) in reloads {
        let has_binds = events.iter().any(|e| matches!(e, Event::Bind(b) if b.at.iter().any(|loc| loc.file == *file)));
        if has_binds {
            let problem = Problem::FileLoadedTwice { file: (*file).to_owned(), times: loads.len() };
            diagnostics.push(general(problem, loads.iter().flat_map(|at| trace(at)).collect()));
        }
    }
}
