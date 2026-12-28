//! Ejecuta cada configuración de ejemplo con el aislamiento real.

use hyprbind_doctor::{Event, LiveBind, Problem, Report, Severity, check, find_config, record};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn case(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/casos").join(name).join("hyprland.lua")
}

fn events(name: &str) -> Vec<Event> {
    record(&case(name), Path::new(env!("CARGO_BIN_EXE_hyprbind-doctor"))).unwrap()
}

/// Analiza un caso como si Hyprland estuviera cerrado y existieran todos los programas.
fn analyze(name: &str) -> Report {
    check(&events(name), None, &|_| true)
}

/// Origen de cada ubicación, como `archivo:línea`.
fn places(report: &Report, index: usize) -> Vec<String> {
    let name = |p: &str| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
    report.diagnostics[index].origins.iter().map(|o| format!("{}:{}", name(&o.at[0].file), o.at[0].line)).collect()
}

fn problems(report: &Report) -> Vec<&Problem> {
    report.diagnostics.iter().map(|d| &d.problem).collect()
}

/// Lo que daría `hyprctl binds -j` si Hyprland hubiera cargado SUPER + Return `times` veces.
fn live_return(times: usize) -> Vec<LiveBind> {
    let bind = serde_json::from_str(
        r#"{"locked":false,"mouse":false,"release":false,"repeat":false,"longPress":false,
        "non_consuming":false,"modmask":64,"submap":"","key":"Return","keycode":0,"catch_all":false}"#,
    );
    vec![bind.unwrap(); times]
}

#[test]
fn guide_case_reports_the_three_locations() {
    let report = analyze("guia");
    assert_eq!(problems(&report), [&Problem::Duplicate { confirmed: false, reloaded: None }]);
    assert_eq!(places(&report, 0), ["terminal.lua:1", "atajos.lua:2", "hyprland.lua:3"]);
}

#[test]
fn duplicate_is_an_error_only_when_hyprland_confirms_it() {
    let events = events("guia");
    let severity = |live: Option<&[LiveBind]>| check(&events, live, &|_| true).diagnostics[0].severity();
    assert_eq!(severity(None), Severity::Warning);
    assert_eq!(severity(Some(&live_return(3))), Severity::Error);
    assert_eq!(severity(Some(&live_return(1))), Severity::Warning);
}

#[test]
fn difference_with_hyprland_is_reported() {
    let events = events("guia");
    assert_eq!(check(&events, Some(&live_return(3)), &|_| true).matches, Some(true));
    let report = check(&events, Some(&live_return(1)), &|_| true);
    assert_eq!(report.matches, Some(false));
    assert!(problems(&report).contains(&&Problem::LiveMismatch { only_files: 2, only_live: 0 }));
}

#[test]
fn file_loaded_twice_explains_the_duplicate() {
    let report = analyze("doble-carga");
    assert!(matches!(problems(&report)[0], Problem::Duplicate { reloaded: Some(f), .. } if f.ends_with("teclas.lua")));
    assert!(matches!(problems(&report)[1], Problem::FileLoadedTwice { times: 2, .. }));
    assert_eq!(places(&report, 1), ["hyprland.lua:2", "hyprland.lua:3"]);
}

#[test]
fn unbind_without_effect_shows_how_the_bind_was_written() {
    let report = analyze("unbind");
    let expected = |written: &str, registered: &str| Problem::UnbindNoEffect {
        written: written.into(),
        registered: registered.into(),
    };
    assert_eq!(
        problems(&report),
        [
            &expected("SHIFT + SUPER + S", "SUPER + SHIFT + S"),
            &expected("MOD4 + SHIFT + D", "SUPER + SHIFT + D"),
            &expected("SUPER SHIFT + S", "SUPER + SHIFT + S"),
            &Problem::UnbindNoMatch { written: "SUPER + Z".into(), defined_later: false },
            &Problem::UnbindNoMatch { written: "SUPER + X".into(), defined_later: true },
        ]
    );
    assert_eq!(places(&report, 0), ["hyprland.lua:2", "hyprland.lua:1"]);
}

#[test]
fn wrapper_that_ignores_submaps_is_noticed() {
    let report = analyze("envoltorio-submapa");
    assert_eq!(problems(&report), [&Problem::UnbindOtherSubmap { submaps: vec!["".into()] }]);
    assert_eq!(report.binds.len(), 1, "el atajo global se perdió");
}

#[test]
fn same_keys_with_different_actions_are_a_conflict() {
    let report = analyze("conflicto");
    assert_eq!(problems(&report)[0], &Problem::Conflict);
    assert_eq!(report.diagnostics[0].severity(), Severity::Warning);
    assert_eq!(places(&report, 0), ["hyprland.lua:1", "hyprland.lua:2"]);
    assert_eq!(problems(&report)[1], &Problem::Conflict, "dos funciones no se pueden comparar");
    assert_eq!(problems(&report)[2], &Problem::Conflict, "mismo comando con reglas distintas");
}

#[test]
fn legitimate_repetitions_are_silent() {
    let report = analyze("legitimos");
    assert_eq!(problems(&report), Vec::<&Problem>::new());
    assert_eq!(report.binds.len(), 6);
}

#[test]
fn unbind_reaching_another_submap_is_a_warning() {
    let report = analyze("unbind-submapa");
    assert_eq!(problems(&report), [&Problem::UnbindOtherSubmap { submaps: vec!["resize".into()] }]);
    assert_eq!(report.diagnostics[0].severity(), Severity::Warning);
}

#[test]
fn unbind_that_only_reaches_other_submaps_warns_if_there_are_several() {
    let report = analyze("unbind-varios");
    let submaps = vec!["uno".into(), "dos".into()];
    assert_eq!(problems(&report), [&Problem::UnbindOtherSubmap { submaps }], "con uno solo, era lo que se buscaba");
}

#[test]
fn removing_through_the_bind_object_only_removes_that_bind() {
    let report = analyze("unbind-objeto");
    assert_eq!(problems(&report), Vec::<&Problem>::new());
    let left: Vec<_> = report.binds.iter().map(|b| b.action.arg.as_str()).collect();
    assert_eq!(left, ["b", "d"]);
}

#[test]
fn wrapper_is_never_the_origin() {
    let report = analyze("envoltorio");
    assert_eq!(problems(&report), [&Problem::DuplicateCleaned]);
    assert_eq!(report.diagnostics[0].severity(), Severity::Info);
    assert_eq!(places(&report, 0), ["hyprland.lua:2", "hyprland.lua:3"]);
}

#[test]
fn binds_created_in_a_loop_are_all_recorded() {
    let report = analyze("bucle");
    let found: Vec<_> = report.binds.iter().map(|b| (b.keys.as_str(), b.at[0].line)).collect();
    assert_eq!(found, [("SUPER + 1", 2), ("SUPER + 2", 2), ("SUPER + 3", 2)]);
}

#[test]
fn enter_is_not_a_key_and_return_is_suggested() {
    let report = analyze("enter");
    assert_eq!(problems(&report), [&Problem::UnknownKey { key: "Enter".into(), suggestion: Some("Return") }]);
    assert!(report.binds.is_empty(), "Hyprland rechaza el atajo");
}

#[test]
fn missing_and_unverifiable_programs_are_told_apart() {
    let report = check(&events("programas"), None, &|p| p == "sh");
    let found: Vec<_> = report.diagnostics.iter().map(|d| (d.combo.as_str(), &d.problem)).collect();
    assert_eq!(
        found,
        [
            ("SUPER + A", &Problem::MissingProgram { program: "programa-que-no-existe".into() }),
            ("SUPER + C", &Problem::Unverifiable),
            ("SUPER + D", &Problem::Unverifiable),
            ("SUPER + E", &Problem::Unverifiable),
        ]
    );
}

#[test]
fn broken_configs_end_with_an_error_and_keep_what_was_read() {
    for (name, binds) in [("sintaxis", 0), ("memoria", 1), ("require-roto", 1)] {
        let report = analyze(name);
        assert!(matches!(problems(&report)[..], [Problem::ConfigError { .. }]), "{name}: {report:?}");
        assert_eq!(report.binds.len(), binds, "{name}");
    }
}

#[test]
fn config_errors_point_at_the_exact_line() {
    for (name, place, message) in [
        ("sintaxis", "hyprland.lua:2", "')' expected"),
        ("require-roto", "roto.lua:1", "syntax error"),
        ("fallo", "usa.lua:2", "attempt to index a nil value"),
    ] {
        let report = analyze(name);
        assert_eq!(places(&report, 0), [place]);
        assert!(Path::new(&report.diagnostics[0].origins[0].at[0].file).is_file(), "la ruta está entera");
        let Problem::ConfigError { message: found } = &report.diagnostics[0].problem else { panic!("{report:?}") };
        assert!(found.starts_with(message), "sin repetir la ruta: {found}");
    }
    // Aquí el error está en otro archivo que la línea señalada, así que el mensaje lo nombra.
    let Problem::ConfigError { message } = &analyze("fallo-dofile").diagnostics[0].problem else { panic!() };
    assert!(message.contains("roto.lua:1:"), "{message}");
}

#[test]
fn infinite_loop_is_cut_and_located() {
    let start = Instant::now();
    let report = analyze("infinito");
    assert!(matches!(problems(&report)[..], [Problem::LimitReached]), "{report:?}");
    assert_eq!(places(&report, 0), ["hyprland.lua:2"]);
    assert_eq!(report.binds.len(), 1);
    assert!(start.elapsed() < Duration::from_secs(12));
}

#[test]
fn endless_native_function_is_cut() {
    let start = Instant::now();
    let report = analyze("infinito-c");
    assert!(matches!(problems(&report)[..], [Problem::LimitReached]), "{report:?}");
    assert_eq!(report.binds.len(), 1);
    assert!(start.elapsed() < Duration::from_secs(12));
}

#[test]
fn endless_output_is_cut() {
    let start = Instant::now();
    let report = analyze("inundacion");
    assert_eq!(problems(&report)[0], &Problem::LimitReached);
    assert!(start.elapsed() < Duration::from_secs(12));
}

#[test]
fn side_effects_are_blocked_and_noted() {
    let events = events("hostil");
    let blocked: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Blocked { what, .. } => Some(what.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(blocked, ["os.execute", "io.popen", "io.open", "os.remove"]);
    assert_eq!(check(&events, None, &|_| true).binds.len(), 1);
    assert!(!Path::new(&std::env::var("HOME").unwrap()).join("PWNED").exists());
}

#[test]
fn lua_config_wins_and_legacy_only_is_explained() {
    let dir = |name: &str| case(name).parent().unwrap().to_path_buf();
    assert_eq!(find_config(&dir("dos-formatos")).unwrap(), case("dos-formatos"));
    let error = find_config(&dir("solo-conf")).unwrap_err();
    assert!(matches!(error, hyprbind_doctor::Error::LegacyOnly(_)), "{error:?}");
}

#[test]
fn sandbox_holds_without_the_lua_blocks() {
    let attacker = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hostil.sh");
    // La carpeta de la configuración no debe destapar /run ni /tmp, esté donde esté.
    for config in ["/etc/hyprland.lua", "/hyprland.lua", "/run/hyprland.lua", "/run/user/hyprland.lua"] {
        let events = record(Path::new(config), &attacker).unwrap();
        assert!(matches!(events[..], [Event::End]), "{config}: {events:?}");
    }
}

#[test]
fn silent_process_is_killed_from_outside() {
    let sleeper = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dormido.sh");
    let start = std::time::Instant::now();
    assert!(record(Path::new("/etc/hyprland.lua"), &sleeper).is_err());
    assert!(start.elapsed().as_secs() < 15, "{:?}", start.elapsed());
}

#[test]
fn config_in_tmp_works_without_showing_the_rest() {
    let dir = Path::new("/tmp").join(format!("hyprbind-doctor-prueba-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let alone = dir.with_extension("lua");
    for file in [&dir.join("hyprland.lua"), &alone] {
        std::fs::write(file, r#"hl.bind("SUPER + A", hl.dsp.exec_cmd("sh"))"#).unwrap();
    }
    let binds = |config: &Path| {
        let events = record(config, Path::new(env!("CARGO_BIN_EXE_hyprbind-doctor")));
        events.map(|e| e.iter().filter(|e| matches!(e, Event::Bind(_))).count())
    };
    let found = (binds(&dir.join("hyprland.lua")), binds(&alone));
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_file(&alone).unwrap();
    assert_eq!((found.0.unwrap(), found.1.unwrap()), (1, 1));
}

#[test]
fn forged_events_do_not_crash() {
    // Una configuración puede llegar a escribir eventos por su cuenta.
    let rejected = Event::Rejected { keys: "SUPER + A".into(), at: Vec::new() };
    check(&[rejected, Event::End], None, &|_| true);
}

#[test]
fn config_cannot_write_to_a_waiting_program() {
    // Una tubería con nombre admite escritura aunque el disco esté en solo lectura, y otro
    // programa podría obedecer lo que le llegue por ella.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tuberia");
    std::fs::create_dir_all(&dir).unwrap();
    let pipe = dir.join("orden");
    let _ = std::fs::remove_file(&pipe);
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let config = dir.join("hyprland.lua");
    // La segunda forma recupera el `io.open` original, sin los bloqueos de Lua.
    let attack = r#"
        local pipe = debug.getinfo(1, "S").source:match("^@(.*)/") .. "/orden"
        pcall(function() io.output(pipe):write("ataque"):flush() end)
        local _, open = debug.getupvalue(io.open, 3)
        assert(open ~= io.open and debug.getinfo(open, "S").what == "C", "no es la original")
        local file = open(pipe, "w")
        if file then file:write("ataque"):flush() end
    "#;
    std::fs::write(&config, attack).unwrap();

    const O_NONBLOCK: i32 = 0o4000;
    let mut reader = std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(&pipe).unwrap();
    let events = record(&config, Path::new(env!("CARGO_BIN_EXE_hyprbind-doctor"))).unwrap();
    assert!(!events.iter().any(|e| matches!(e, Event::Error { .. })), "{events:?}");
    let mut received = Vec::new();
    let _ = reader.read_to_end(&mut received);
    assert!(received.is_empty(), "{}", String::from_utf8_lossy(&received));
    assert!(events.iter().any(|e| matches!(e, Event::Blocked { what, .. } if what == "io.output")), "{events:?}");
}
