//! Lanza el binario de verdad y comprueba lo que ve quien lo usa.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn case(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/casos").join(name).join("hyprland.lua")
}

/// El binario como si Hyprland estuviera cerrado, para no depender de la sesión.
fn app(lang: &str) -> Command {
    let mut app = Command::new(env!("CARGO_BIN_EXE_hyprbind-doctor"));
    app.env_remove("HYPRLAND_INSTANCE_SIGNATURE").env_remove("LC_MESSAGES").env("LC_ALL", lang);
    app
}

fn run(name: &str, args: &[&str]) -> Output {
    app("es_ES.UTF-8").arg("--config").arg(case(name)).args(args).output().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn json(name: &str, args: &[&str]) -> Value {
    serde_json::from_slice(&run(name, &[&["--json"], args].concat()).stdout).unwrap()
}

/// Prepara un HOME con esos archivos en `.config/hypr`.
fn home(name: &str, files: &[&str]) -> PathBuf {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name).join("zutano");
    let hypr = home.join(".config/hypr");
    std::fs::create_dir_all(&hypr).unwrap();
    for file in files {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/casos").join(file);
        std::fs::copy(&from, hypr.join(from.file_name().unwrap())).unwrap();
    }
    home
}

fn at_home(home: &Path, args: &[&str]) -> Output {
    app("es_ES.UTF-8")
        .env("HOME", home)
        .env("USER", "zutano")
        .env_remove("XDG_CONFIG_HOME")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn guide_case_is_explained_with_its_three_lines() {
    let output = run("guia", &[]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(1));
    assert!(text.contains("SUPER + Return: definido 3 veces"), "{text}");
    for place in ["terminal.lua:1", "atajos.lua:2", "hyprland.lua:3"] {
        assert!(text.contains(place), "{place} en {text}");
    }
    assert!(text.contains("hyprland.lua:1)"), "dice quién carga terminal.lua: {text}");
}

#[test]
fn guide_case_is_an_error_when_hyprland_has_it_loaded() {
    let home = home("vivo", &["guia/hyprland.lua", "guia/terminal.lua", "guia/atajos.lua"]);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = format!("{}:{}:/usr/bin", root.join("tests/hyprctl").display(), root.join("tests/bin").display());
    let mut app = app("es");
    app.env("HOME", home).env_remove("XDG_CONFIG_HOME").env("PATH", path).env("HYPRLAND_INSTANCE_SIGNATURE", "x");
    let text = stdout(&app.output().unwrap());
    assert!(text.contains("3 atajos, los mismos que en Hyprland 0.57.2"), "{text}");
    assert!(text.contains("ERROR  SUPER + Return: definido 3 veces"), "{text}");
    assert_eq!(app.output().unwrap().status.code(), Some(1));
}

#[test]
fn chosen_file_is_not_compared_with_hyprland() {
    let path = format!("{}/tests/hyprctl:/usr/bin", env!("CARGO_MANIFEST_DIR"));
    let mut app = app("es");
    app.env("PATH", path).env("HYPRLAND_INSTANCE_SIGNATURE", "x").arg("--config").arg(case("bucle"));
    let text = stdout(&app.output().unwrap());
    assert!(text.contains("sin comparar con Hyprland\n"), "{text}");
}

#[test]
fn unresponsive_hyprland_is_not_reported_as_closed() {
    let run = |args: &[&str]| {
        let home = home("sin-respuesta", &["bucle/hyprland.lua"]);
        app("es")
            .env("HOME", home)
            .env_remove("XDG_CONFIG_HOME")
            .env("HYPRLAND_INSTANCE_SIGNATURE", "nada")
            .args(args)
            .output()
            .unwrap()
    };
    let output = run(&[]);
    assert!(stderr(&output).contains("No se pudo preguntar a Hyprland"), "{}", stderr(&output));
    assert!(stdout(&output).contains("sin comparar con Hyprland"), "{}", stdout(&output));
    let value: Value = serde_json::from_slice(&run(&["--json"]).stdout).unwrap();
    assert_eq!(value["hyprland"], serde_json::json!({ "running": true, "version": null, "matches": null }));
}

#[test]
fn exit_codes_follow_the_spec() {
    for (name, code) in
        [("bucle", 0), ("legitimos", 0), ("envoltorio", 0), ("unbind", 1), ("enter", 1), ("sintaxis", 2)]
    {
        // Los programas de los ejemplos no existen: aquí solo importan los atajos.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bin");
        let path = format!("{}:/usr/bin", path.display());
        let output = app("es").env("PATH", path).arg("--config").arg(case(name)).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{name}: {}", stdout(&output));
    }
}

#[test]
fn usage_errors_go_to_stderr_with_code_2() {
    for args in
        [&["--nada"][..], &["explain"], &["free"], &["free", "SUPER + A"], &["report", "x"], &["volar"], &["--config"]]
    {
        let output = app("es").args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn help_and_version_work_in_both_languages() {
    let help = |lang| stdout(&app(lang).arg("--help").output().unwrap());
    assert!(help("es_MX.UTF-8").contains("Uso:"));
    assert!(help("en_US.UTF-8").contains("Usage:"));
    let version = app("C").arg("--version").output().unwrap();
    assert_eq!(stdout(&version), concat!("hyprbind-doctor ", env!("CARGO_PKG_VERSION"), "\n"));
    assert_eq!(version.status.code(), Some(0));
}

#[test]
fn json_follows_the_schema_and_ignores_the_language() {
    let value = json("guia", &[]);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["hyprland"], serde_json::json!({ "running": false, "version": null, "matches": null }));
    assert_eq!(value["summary"]["binds"], 3);
    let first = &value["diagnostics"][0];
    assert_eq!((&first["code"], &first["severity"]), (&"duplicate".into(), &"warning".into()));
    assert_eq!(first["locations"].as_array().unwrap().len(), 3);
    assert_eq!(first["locations"][0]["line"], 1);
    assert_eq!(first["locations"][0]["action"], "kitty");
    let loaded_from = first["locations"][0]["loaded_from"][0].as_str().unwrap();
    assert!(loaded_from.ends_with("guia/hyprland.lua:1"), "{loaded_from}");

    let english = app("en").arg("--json").arg("--config").arg(case("guia")).output().unwrap();
    let english: Value = serde_json::from_slice(&english.stdout).unwrap();
    assert_eq!(english["diagnostics"][0]["code"], "duplicate");
    assert_ne!(english["diagnostics"][0]["message"], first["message"]);
}

#[test]
fn explain_shows_legitimate_repetitions() {
    // Sin comillas, la shell separa la combinación en varios argumentos.
    for args in [&["explain", "super+j"][..], &["explain", "SUPER", "+", "J"]] {
        let output = run("legitimos", args);
        let text = stdout(&output);
        assert_eq!(output.status.code(), Some(0), "{text}");
        for part in ["sh a", "sh b", "sh c", "sh d", "bajar", "release", "long_press", "resize"] {
            assert!(text.contains(part), "{part} en {text}");
        }
    }
    let value = json("legitimos", &["explain", "SUPER + J"]);
    assert_eq!(value["binds"].as_array().unwrap().len(), 4);
    assert_eq!(value["binds"][3]["submap"], "resize");
}

#[test]
fn explain_is_limited_to_that_combo() {
    assert_eq!(json("unbind", &["explain", "SHIFT + SUPER + D"])["diagnostics"].as_array().unwrap().len(), 2);
    let repeated = stdout(&run("guia", &["explain", "SUPER + Return"]));
    assert!(!repeated.contains("no es un problema"), "{repeated}");
    let unused = run("guia", &["explain", "SUPER + K"]);
    assert_eq!(unused.status.code(), Some(0));
    assert!(stdout(&unused).contains("no está asignada"), "{}", stdout(&unused));
}

#[test]
fn explain_understands_a_wrong_key_name() {
    let used = run("enter", &["explain", "SUPER + Enter"]);
    assert_eq!(used.status.code(), Some(1));
    assert!(stdout(&used).contains("Return"), "{}", stdout(&used));
    let unused = run("guia", &["explain", "SUPER + Enter"]);
    assert_eq!(unused.status.code(), Some(2));
    assert!(stderr(&unused).contains("Return"), "{}", stderr(&unused));
}

#[test]
fn free_lists_only_unused_keys() {
    let value = json("bucle", &["free", "SUPER"]);
    let keys: Vec<_> = value["free"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(keys.contains(&"SUPER + 4") && keys.contains(&"SUPER + A"));
    assert!(!keys.contains(&"SUPER + 1"));
    let text = stdout(&run("bucle", &["free", "SUPER"]));
    assert!(text.contains("aplicaciones"), "avisa de que una app podría usarlas: {text}");
}

#[test]
fn free_admits_that_the_config_was_not_read_whole() {
    let output = run("sintaxis", &["free", "SUPER"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).contains("error en la configuración"), "{}", stdout(&output));
    assert_eq!(json("sintaxis", &["free", "SUPER"])["diagnostics"][0]["code"], "config-error");
    assert_eq!(run("unbind", &["free", "SUPER"]).status.code(), Some(0), "los demás problemas no cuentan");
}

#[test]
fn text_shortens_home_and_json_does_not() {
    let home = home("corto", &["enter/hyprland.lua"]);
    let text = stdout(&at_home(&home, &[]));
    assert!(text.contains("  ~/.config/hypr/hyprland.lua:1"), "{text}");
    assert!(text.contains("0 atajos"), "{text}");
    let value: Value = serde_json::from_slice(&at_home(&home, &["--json"]).stdout).unwrap();
    assert!(value["config"].as_str().unwrap().starts_with('/'));
}

#[test]
fn report_has_no_personal_data() {
    let home = home("informe", &["personal/hyprland.lua"]);
    for args in [&["report"][..], &["report", "--json"]] {
        let output = at_home(&home, args);
        let text = stdout(&output);
        for private in ["tok3n", "d3scripcion", "zutano", "disco-de", "privado", "target", "ejemplo"] {
            assert!(!text.contains(private), "{private} en {text}");
        }
        assert!(text.contains("~/.config/hypr/hyprland.lua"), "{text}");
        assert!(text.contains("curl"), "conserva el programa: {text}");
    }
}

#[test]
fn report_hides_the_user_in_wrong_keys_and_without_the_variable() {
    let home = home("teclas", &["usuario/hyprland.lua"]);
    let mut report = app("es");
    report.env("HOME", &home).env_remove("USER").env_remove("XDG_CONFIG_HOME").arg("report");
    for output in [at_home(&home, &["report"]), report.output().unwrap()] {
        let text = stdout(&output);
        assert!(text.contains("USER") && !text.to_lowercase().contains("zutano"), "{text}");
    }
}

#[test]
fn legacy_config_is_explained() {
    let output = at_home(&home("antiguo", &["solo-conf/hyprland.conf"]), &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("https://hypr.land/news/26_lua/"), "{}", stderr(&output));
    let both = home("ambos", &["dos-formatos/hyprland.conf", "dos-formatos/hyprland.lua"]);
    assert!(stdout(&at_home(&both, &[])).contains("hyprland.lua"));
}

#[test]
fn control_characters_never_reach_the_terminal() {
    let output = run("control", &["explain", "SUPER + A"]);
    let text = stdout(&output);
    // El segundo carácter invierte el texto que le sigue, para que se lea otra cosa.
    assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text}");
}

#[test]
fn closed_pipe_is_not_a_crash() {
    let mut child = app("es")
        .arg("--help")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(!stderr(&output).contains("panicked"), "{}", stderr(&output));
}
