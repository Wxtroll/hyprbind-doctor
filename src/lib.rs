//! Motor de HyprBind Doctor: ejecuta la configuración de Hyprland aislada,
//! anota sus atajos y clasifica los problemas. También prepara los textos que comparten la terminal
//! y la ventana, pero no muestra nada.

mod analysis;
mod check;
mod combo;
mod command;
mod keyboard;
mod live;
pub mod output;
mod privacy;
mod query;
mod sandbox;
pub mod text;

pub use analysis::{Analysis, analyze, forum_report};
pub use check::{Diagnostic, Origin, Problem, Report, Severity, check};
pub use combo::{Combo, ComboError, suggest_key};
pub use command::program_exists;
pub use keyboard::{Board, COLUMNS, Cap, Key, MODIFIERS, Slot, board, held, keys, locate};
pub use live::{Layout, Live, LiveBind, layout, live};
pub use privacy::{Identity, anonymize};
pub use query::{explain, free};
pub use sandbox::{record, run_inside};

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Una línea de un archivo de configuración.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Loc {
    pub file: String,
    pub line: i64,
}

/// Lo que hace un atajo. `kind` es el nombre dentro de `hl.dsp`, o `function`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Action {
    pub kind: String,
    pub arg: String,
    pub extra: String,
}

/// Un atajo aceptado. `at` empieza en la línea que lo pidió y sigue con quién la llamó.
#[derive(Debug, Clone, Deserialize)]
pub struct Bind {
    pub id: u32,
    pub keys: String,
    pub submap: String,
    pub flags: Vec<String>,
    pub device: String,
    pub desc: String,
    pub action: Action,
    pub at: Vec<Loc>,
}

impl Action {
    /// El comando de shell que lanza, si lanza uno.
    pub fn command(&self) -> Option<&str> {
        matches!(self.kind.as_str(), "exec_cmd" | "exec_raw").then_some(self.arg.as_str())
    }
}

impl Bind {
    pub(crate) fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }
}

/// Lo que ocurrió al ejecutar la configuración, en orden.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "ev", rename_all = "lowercase")]
pub enum Event {
    File {
        path: String,
        at: Vec<Loc>,
    },
    Bind(Bind),
    Rejected {
        keys: String,
        at: Vec<Loc>,
    },
    /// `handle` es el `id` del atajo, si se quitó con el objeto que devuelve `hl.bind`.
    Unbind {
        keys: String,
        submap: String,
        handle: Option<u32>,
        wrapped: bool,
        at: Vec<Loc>,
    },
    Blocked {
        what: String,
    },
    Error {
        msg: String,
        at: Vec<Loc>,
    },
    Timeout {
        at: Vec<Loc>,
    },
    End,
}

/// Motivo por el que no se pudo hacer el análisis.
#[derive(Debug)]
pub enum Error {
    /// Solo existe `hyprland.conf`, el formato que Hyprland 0.57 eliminó.
    LegacyOnly(PathBuf),
    /// No hay `hyprland.lua` en esa carpeta.
    NoConfig(PathBuf),
    /// bubblewrap no está instalado o no pudo crear el aislamiento.
    Sandbox(String),
    /// `hyprctl` falló o dio algo que no se entiende.
    Hyprctl(String),
}

/// Busca `hyprland.lua` en la carpeta de configuración de Hyprland.
pub fn find_config(dir: &Path) -> Result<PathBuf, Error> {
    let (lua, conf) = (dir.join("hyprland.lua"), dir.join("hyprland.conf"));
    if lua.is_file() {
        Ok(lua)
    } else if conf.is_file() {
        Err(Error::LegacyOnly(conf))
    } else {
        Err(Error::NoConfig(dir.to_owned()))
    }
}
