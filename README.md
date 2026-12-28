# HyprBind Doctor

[Español](README.es.md)

Explains why a [Hyprland](https://hypr.land) keybind does not do what it should. It finds the exact file and line, says what is wrong and suggests the change. It never edits your configuration.

```
$ hyprbind-doctor
~/.config/hypr/hyprland.lua
3 binds, the same as in Hyprland 0.57.2

ERROR  SUPER + Return: defined 3 times with the same action. Hyprland runs all of them
  ~/.config/hypr/terminal.lua:1  kitty
    (loaded from ~/.config/hypr/hyprland.lua:1)
  ~/.config/hypr/binds.lua:2  kitty
    (loaded from ~/.config/hypr/hyprland.lua:2)
  ~/.config/hypr/hyprland.lua:3  kitty
  → Keep only one of these lines.

Errors: 1, warnings: 0
```

It also detects different binds on the same keys, `hl.unbind` calls that remove nothing or too much, keys that do not exist (`Enter` instead of `Return`), programs that are not installed, files loaded twice, and differences between your files and what Hyprland has loaded.

## Usage

| Command | What it does |
|---|---|
| `hyprbind-doctor` | Checks the configuration and shows the problems |
| `hyprbind-doctor explain "SUPER + Return"` | What a combo does and where it is defined |
| `hyprbind-doctor free "SUPER + SHIFT"` | Unused keys with those modifiers |
| `hyprbind-doctor report` | Report for forums, without personal data. Read it before you publish it |

`--json` gives output for scripts and `--config FILE` checks another file. The exit code is 0 without errors or warnings, 1 with them, and 2 if the check was not possible.

Messages are in Spanish if your locale is, and in English otherwise.

## Window

`hyprbind-doctor-gtk` shows the same results on a keyboard drawn with your layout: which keys are unused, in use or have problems, and the file and line of every keybind.

F5 checks again and Ctrl+Shift+C copies the forum report.

## Requirements

- Hyprland 0.55 or later with a Lua configuration. Tested on 0.57.2.
- bubblewrap, Lua 5.5, libxkbcommon and a kernel with Landlock.
- For the window, GTK 4.18 and libadwaita 1.7, or later.

It does not need root or network access.

## Install

On Arch Linux and derivatives, build the packages and install them with pacman:

```bash
git clone https://github.com/Wxtroll/hyprbind-doctor
```
```bash
cd hyprbind-doctor/aur && makepkg -si
```

This installs `hyprbind-doctor`, for the terminal, and `hyprbind-doctor-gtk`, the window, which shows up in your application menu. Each one works without the other.

It is not in the AUR yet. To remove it: `sudo pacman -Rns hyprbind-doctor hyprbind-doctor-gtk`.

To build only the program, with `rust`, `lua`, `libxkbcommon`, `bubblewrap` and `base-devel` installed, run `cargo build --release --locked`. It ends up in `target/release/hyprbind-doctor`. For the window too, install `libadwaita` and add `--features gui`.

## Is it safe?

Your configuration is a program, so the only way to know which line created each keybind is to run it. HyprBind Doctor runs it in a sandbox, against a simulated Hyprland: no network, no writing, no launching programs, no access to your session, and a time limit. If the sandbox is not available, nothing is run.

The configuration can still read your files, as it can in Hyprland, but it cannot change them or send them anywhere.

## Known limits

- Tested with a plain configuration and with HyDE. Other frameworks, such as Omarchy, are untested.
- A configuration that depends on monitors, windows or devices does not see your real session, so it could register other keybinds.
- Keybinds created after loading (events, timers) only appear as a difference with Hyprland.
- A key written by code (`code:36`) is not compared with the same key written by name (`Return`).
- With Hyprland closed, the window draws the default system layout, not the one in your configuration.

The full list and the JSON format are in [SPEC.md](SPEC.md) (in Spanish).

## License

[MIT](LICENSE)
