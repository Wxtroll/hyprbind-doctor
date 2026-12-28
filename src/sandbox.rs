//! Ejecuta la configuración del usuario dentro de bubblewrap: sin red, sin
//! escritura en disco y sin acceso a los sockets de la sesión.

use crate::{Combo, Error, Event};
use mlua::{HookTriggers, Lua};
use std::ffi::{OsString, c_long};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio, exit};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Argumento con el que el programa se relanza a sí mismo dentro del aislamiento.
const INSIDE: &str = "__inside";

/// Un bucle en Lua se corta aquí, y se sabe en qué línea estaba.
const LUA_LIMIT: Duration = Duration::from_secs(5);
/// Límite para todo lo demás, como una función nativa que no termina.
const TOTAL_LIMIT: Duration = Duration::from_secs(8);
/// Límite que se aplica desde fuera, por si el proceso aislado no respeta los suyos.
const OUTER_LIMIT: Duration = Duration::from_secs(10);
const MEMORY_LIMIT: usize = 512 * 1024 * 1024;
const OUTPUT_LIMIT: u64 = 8 * 1024 * 1024;

/// Variables que la configuración puede necesitar. El resto no entra.
const ENVIRONMENT: [&str; 12] = [
    "HOME",
    "USER",
    "PATH",
    "LANG",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_DIRS",
    "XDG_DATA_DIRS",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_DESKTOP",
];

/// Ejecuta `config` aislada y devuelve lo que hizo.
///
/// `exe` es el binario de la app, que se relanza dentro del aislamiento y
/// debe empezar por [`run_inside`].
pub fn record(config: &Path, exe: &Path) -> Result<Vec<Event>, Error> {
    let failed = |e: std::io::Error| Error::Sandbox(e.to_string());
    let config = std::path::absolute(config).map_err(failed)?;

    let mut bwrap = Command::new("bwrap");
    // El entorno se limpia aquí y no con `--clearenv`: el primer proceso del aislamiento es
    // una copia de bwrap, y la configuración podría leer sus variables en /proc/1/environ.
    bwrap.env_clear().envs(ENVIRONMENT.iter().filter_map(|name| Some((name, std::env::var_os(name)?))));
    bwrap.args(["--unshare-all", "--die-with-parent", "--new-session", "--cap-drop", "ALL"]).args([
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/run",
        "--tmpfs",
        "/tmp",
    ]);
    // Lo único que se destapa de /run y /tmp, donde están los sockets de la sesión, es la
    // carpeta de la configuración si está dentro de /tmp, o solo el archivo si está suelto.
    if let Ok(dir) = config.parent().unwrap_or(Path::new("/")).canonicalize()
        && dir.starts_with("/tmp")
    {
        let visible = if dir == Path::new("/tmp") { config.as_path() } else { dir.as_path() };
        bwrap.arg("--ro-bind").args([visible, visible]);
    }
    bwrap
        .arg("--ro-bind")
        .args([exe, Path::new("/tmp/hyprbind-doctor")])
        .args(["--remount-ro", "/tmp", "--remount-ro", "/run", "--remount-ro", "/dev", "--chdir", "/"])
        .args(["/tmp/hyprbind-doctor", INSIDE])
        .arg(&config);

    let mut child = bwrap.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(failed)?;
    let stdout = child.stdout.take();
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut lines = Vec::new();
        let read = stdout.map_or(Ok(0), |out| out.take(OUTPUT_LIMIT).read_to_end(&mut lines));
        // Si nadie espera ya el aviso, el resultado se recoge igual con `join`.
        let _ = sender.send(());
        read.map(|_| lines)
    });
    // Ya se leyó todo, o el proceso ignoró sus propios límites: en los dos casos sobra.
    let _ = receiver.recv_timeout(OUTER_LIMIT);
    child.kill().map_err(failed)?;
    let output = child.wait_with_output().map_err(failed)?;
    let lines = reader.join().unwrap_or_else(|_| Ok(Vec::new())).map_err(failed)?;

    let events: Vec<Event> =
        lines.split(|&b| b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect();
    if events.is_empty() {
        return Err(Error::Sandbox(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
    }
    Ok(events)
}

fn write_line(line: &[u8]) {
    let mut out = std::io::stdout().lock();
    // Si nadie lee la salida, no queda nada útil que hacer.
    if out.write_all(line).and_then(|()| out.write_all(b"\n")).is_err() {
        exit(1);
    }
}

unsafe extern "C" {
    fn syscall(number: c_long, ...) -> c_long;
}

/// Prohíbe a este proceso escribir, crear, borrar y ejecutar, con Landlock.
///
/// Un disco en solo lectura no basta: las tuberías con nombre admiten escritura igualmente,
/// y al otro lado puede haber un programa que obedezca lo que reciba.
fn deny_writes() -> std::io::Result<()> {
    // Los números son los mismos en todas las arquitecturas.
    const CREATE_RULESET: c_long = 444;
    const RESTRICT_SELF: c_long = 446;
    // Los 13 permisos de la primera versión de Landlock, menos leer archivos y carpetas.
    let denied: u64 = 0x1fff & !0b1100;
    // SAFETY: el núcleo solo lee los 8 bytes de `denied`, que sigue vivo durante la llamada.
    let rules = unsafe { syscall(CREATE_RULESET, &raw const denied, size_of_val(&denied), 0 as c_long) };
    // SAFETY: esta llamada solo recibe números. Si la anterior falló, esta también falla.
    if unsafe { syscall(RESTRICT_SELF, rules, 0 as c_long) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Lo primero que hace el programa: si [`record`] lo relanzó dentro del aislamiento,
/// ejecuta la configuración y devuelve con qué código salir.
pub fn run_inside(args: &[OsString]) -> Option<ExitCode> {
    let [first, config] = args else { return None };
    (first == INSIDE).then(|| match interpret(&config.to_string_lossy()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    })
}

/// No llamar fuera del aislamiento: ejecuta `config`.
fn interpret(config: &str) -> mlua::Result<()> {
    deny_writes().map_err(|e| mlua::Error::runtime(format!("Landlock: {e}")))?;
    std::thread::spawn(|| {
        std::thread::sleep(TOTAL_LIMIT);
        write_line(br#"{"ev":"timeout","at":[]}"#);
        exit(1);
    });

    // SAFETY: la variante segura no incluye `debug`, que hace falta para saber el
    // origen de cada atajo. Lo que podría romper la memoria (módulos nativos y
    // bytecode) solo afecta a este proceso aislado, que no tiene nada que proteger.
    let lua = unsafe { Lua::unsafe_new() };
    lua.set_memory_limit(MEMORY_LIMIT)?;

    let start = Instant::now();
    lua.set_global_hook(HookTriggers::new().every_nth_instruction(10_000), move |_, debug| {
        if start.elapsed() > LUA_LIMIT {
            let source = debug.source().source.unwrap_or_default().into_owned();
            let at = match (source.strip_prefix('@'), debug.current_line()) {
                (Some(file), Some(line)) => serde_json::json!([{ "file": file, "line": line }]),
                _ => serde_json::json!([]),
            };
            write_line(serde_json::json!({ "ev": "timeout", "at": at }).to_string().as_bytes());
            exit(1);
        }
        Ok(mlua::VmState::Continue)
    })?;

    let write = lua.create_function(|_, line: mlua::LuaString| {
        write_line(line.to_string_lossy().as_bytes());
        Ok(())
    })?;
    let valid = lua.create_function(|_, keys: mlua::LuaString| Ok(Combo::parse(&keys.to_string_lossy()).is_ok()))?;
    lua.load(include_str!("hl.lua")).set_name("=hl").call((config, write, valid))
}
