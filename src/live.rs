//! Atajos que Hyprland tiene cargados ahora mismo.

use crate::{Bind, Combo, Error};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::process::Command;

/// Un atajo de `hyprctl binds -j`. Solo los campos que también conocen los archivos.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct LiveBind {
    modmask: u32,
    key: String,
    keycode: u32,
    catch_all: bool,
    submap: String,
    locked: bool,
    mouse: bool,
    release: bool,
    repeat: bool,
    #[serde(rename = "longPress")]
    long_press: bool,
    non_consuming: bool,
}

impl LiveBind {
    /// Unifica mayúsculas, que no cambian la tecla.
    pub(crate) fn normalized(mut self) -> Self {
        self.key.make_ascii_lowercase();
        self
    }

    /// Cómo mostraría `hyprctl` un atajo de los archivos.
    pub(crate) fn expected(bind: &Bind, combo: &Combo) -> Self {
        let flag = |name: &str| bind.flags.iter().any(|f| f == name);
        let name = combo.last_name();
        let keycode = name.strip_prefix("code:").and_then(|c| c.parse().ok());
        let catch_all = name == "catchall";
        Self {
            modmask: combo.mods,
            key: if catch_all || keycode.is_some() { String::new() } else { name.to_owned() },
            keycode: keycode.unwrap_or(0),
            catch_all,
            submap: bind.submap.clone(),
            locked: flag("locked"),
            mouse: flag("mouse"),
            release: flag("release") || flag("click") || flag("drag"),
            repeat: flag("repeating"),
            long_press: flag("long_press"),
            non_consuming: flag("non_consuming"),
        }
        .normalized()
    }
}

/// Lo que Hyprland dice de sí mismo.
#[derive(Debug)]
pub struct Live {
    pub version: String,
    pub binds: Vec<LiveBind>,
}

fn hyprctl<T: DeserializeOwned>(request: &str) -> Result<T, Error> {
    let output = Command::new("hyprctl").args([request, "-j"]).output().map_err(|e| Error::Hyprctl(e.to_string()))?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(Error::Hyprctl(text.trim().to_owned()));
    }
    serde_json::from_str(&text).map_err(|e| Error::Hyprctl(e.to_string()))
}

/// Pregunta a Hyprland por su versión y sus atajos. Devuelve `None` si no está abierto.
pub fn live() -> Result<Option<Live>, Error> {
    #[derive(Deserialize)]
    struct Version {
        version: String,
    }

    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none_or(|v| v.is_empty()) {
        return Ok(None);
    }
    let Version { version } = hyprctl("version")?;
    Ok(Some(Live { version, binds: hyprctl("binds")? }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;

    #[test]
    fn click_and_drag_are_shown_as_release() {
        for (flag, release) in [("click", true), ("drag", true), ("release", true), ("locked", false)] {
            let bind = Bind {
                id: 0,
                keys: "SUPER + A".into(),
                submap: String::new(),
                flags: vec![flag.into()],
                device: String::new(),
                desc: String::new(),
                action: Action { kind: "exec_cmd".into(), arg: "x".into(), extra: String::new() },
                at: Vec::new(),
            };
            let combo = Combo::parse(&bind.keys).unwrap();
            assert_eq!(LiveBind::expected(&bind, &combo).release, release, "{flag}");
        }
    }
}
