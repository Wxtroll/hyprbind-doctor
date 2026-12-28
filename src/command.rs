//! Averigua qué programa lanza un comando, sin adivinar.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Si un programa se puede ejecutar: por ruta, o buscándolo en el PATH de esta terminal.
pub fn program_exists(program: &str) -> bool {
    let executable = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if let Some(rest) = program.strip_prefix("~/") {
        return std::env::home_dir().is_some_and(|home| executable(&home.join(rest)));
    }
    if program.contains('/') {
        return executable(Path::new(program));
    }
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| executable(&dir.join(program))))
}

/// Primer programa de un comando de shell, o `None` si no se puede saber con certeza:
/// variables, tuberías, varias órdenes, comodines en el programa, etc.
pub(crate) fn program(command: &str) -> Option<&str> {
    const SHELL_WORDS: [&str; 18] = [
        "exec", "cd", "if", "for", "while", "until", "case", "eval", ".", "source", "export", "set", "unset",
        "command", "function", "time", "{", "!",
    ];

    let mut quote = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => {}
            (_, '$' | '`') => return None,
            (_, '\\') => {
                chars.next();
            }
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '|' | '&' | ';' | '<' | '>' | '(' | ')' | '\n') => return None,
            (None, _) => {}
        }
    }

    let first = command.split_whitespace().next()?;
    let unclear =
        quote.is_some() || first.contains(['\'', '"', '\\', '=', '*', '?', '[', '#']) || SHELL_WORDS.contains(&first);
    (!unclear).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::program;

    #[test]
    fn plain_commands_give_their_program() {
        assert_eq!(program("kitty"), Some("kitty"));
        assert_eq!(program("  wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+"), Some("wpctl"));
        assert_eq!(program("sh -c 'a | b && $c'"), Some("sh"));
        assert_eq!(program("~/bin/menu --fast"), Some("~/bin/menu"));
    }

    #[test]
    fn anything_the_shell_interprets_is_unknown() {
        for command in [
            "",
            "$TERMINAL",
            "a | b",
            "a && b",
            "a; b",
            "a $(b)",
            "echo \"$HOME\"",
            "FOO=1 kitty",
            "exec kitty",
            "a > f",
            "'mi programa'",
            "a 'sin cerrar",
            "[workspace 1] kitty",
        ] {
            assert_eq!(program(command), None, "{command}");
        }
    }
}
