# HyprBind Doctor

[English](README.md)

Explica por qué un atajo de [Hyprland](https://hypr.land) no hace lo que debería. Encuentra el archivo y la línea exactos, dice qué falla y propone el cambio. Nunca modifica tu configuración.

```
$ hyprbind-doctor
~/.config/hypr/hyprland.lua
3 atajos, los mismos que en Hyprland 0.57.2

ERROR  SUPER + Return: definido 3 veces con la misma acción. Hyprland las ejecuta todas
  ~/.config/hypr/terminal.lua:1  kitty
    (cargado desde ~/.config/hypr/hyprland.lua:1)
  ~/.config/hypr/atajos.lua:2  kitty
    (cargado desde ~/.config/hypr/hyprland.lua:2)
  ~/.config/hypr/hyprland.lua:3  kitty
  → Deja solo una de estas líneas.

Errores: 1, avisos: 0
```

También detecta atajos distintos con las mismas teclas, `hl.unbind` que no quitan nada o quitan de más, teclas que no existen (`Enter` en vez de `Return`), programas sin instalar, archivos cargados dos veces y diferencias entre tus archivos y lo que Hyprland tiene cargado.

## Uso

| Comando | Qué hace |
|---|---|
| `hyprbind-doctor` | Revisa la configuración y muestra los problemas |
| `hyprbind-doctor explain "SUPER + Return"` | Qué hace una combinación y dónde está definida |
| `hyprbind-doctor free "SUPER + SHIFT"` | Teclas libres con esos modificadores |
| `hyprbind-doctor report` | Informe para foros, sin datos personales. Repásalo antes de publicarlo |

`--json` da una salida para scripts y `--config ARCHIVO` analiza otro archivo. El código de salida es 0 sin errores ni avisos, 1 si los hay y 2 si no se pudo analizar.

Los mensajes salen en español si tu sistema está en español; si no, en inglés.

## Ventana

`hyprbind-doctor-gtk` muestra lo mismo sobre un teclado dibujado con tu distribución: qué teclas están libres, en uso o con problemas, y en qué archivo y línea está cada atajo.

F5 vuelve a revisar y Ctrl+Shift+C copia el informe para foros.

## Requisitos

- Hyprland 0.55 o posterior con la configuración en Lua. Probado en 0.57.2.
- bubblewrap, Lua 5.5, libxkbcommon y un núcleo con Landlock.
- Para la ventana, GTK 4.18 y libadwaita 1.7, o posteriores.

No necesita root ni red.

## Instalar

En Arch Linux y derivadas, construye los paquetes e instálalos con pacman:

```bash
git clone https://github.com/Wxtroll/hyprbind-doctor
```
```bash
cd hyprbind-doctor/aur && makepkg -si
```

Se instalan `hyprbind-doctor`, para la terminal, y `hyprbind-doctor-gtk`, la ventana, que aparece en tu menú de aplicaciones. Cada uno funciona sin el otro.

Todavía no está en AUR. Para quitarlos: `sudo pacman -Rns hyprbind-doctor hyprbind-doctor-gtk`.

Para construir solo el programa, con `rust`, `lua`, `libxkbcommon`, `bubblewrap` y `base-devel` instalados, usa `cargo build --release --locked`. Queda en `target/release/hyprbind-doctor`. Para tener también la ventana, instala `libadwaita` y añade `--features gui`.

## ¿Es seguro?

Tu configuración es un programa, así que la única forma de saber qué línea creó cada atajo es ejecutarla. HyprBind Doctor lo hace aislándola, con un Hyprland simulado: sin red, sin escribir, sin lanzar programas, sin acceso a tu sesión y con límite de tiempo. Si el aislamiento no está disponible, no ejecuta nada.

La configuración sí puede leer tus archivos, igual que en Hyprland, pero no cambiarlos ni enviarlos a ninguna parte.

## Límites conocidos

- Probado con una configuración simple y con HyDE. Otros frameworks, como Omarchy, están sin probar.
- Una configuración que dependa de monitores, ventanas o dispositivos no ve tu sesión real y podría registrar otros atajos.
- Los atajos creados después de cargar (eventos, temporizadores) solo aparecen como diferencia con Hyprland.
- Una tecla escrita por código (`code:36`) no se compara con la misma escrita por nombre (`Return`).
- Con Hyprland cerrado, la ventana dibuja la distribución predeterminada del sistema, no la de tu configuración.

La lista completa y el formato del JSON están en [SPEC.md](SPEC.md).

## Licencia

[MIT](LICENSE)
