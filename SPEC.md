# HyprBind Doctor: especificación de la versión 1

Estado: aprobada · 2026-12-28

## Objetivo

Explicar por qué un atajo de Hyprland no hace lo que debería. Diagnostica, detecta conflictos y recomienda correcciones; nunca modifica la configuración.

**Caso guía:** SUPER + Return abre tres terminales. La app responde "este atajo está definido 3 veces" y da el archivo y la línea de cada una.

**Alcance:** Hyprland 0.55 o superior (probado en 0.57.2), configuración en Lua, solo terminal.

## Comandos

| Comando | Qué hace |
|---|---|
| `hyprbind-doctor` | Revisa la configuración y muestra los problemas |
| `hyprbind-doctor explain "SUPER + Return"` | Qué hace esa combinación, dónde se definió y qué problemas tiene |
| `hyprbind-doctor free "SUPER"` | Teclas libres con esos modificadores. Avisa de que una app podría usarlas por su cuenta |
| `hyprbind-doctor report` | Informe para foros, sin datos personales |

Opciones: `--json` (en todos), `--config ARCHIVO`, `--help`, `--version`. Con `--config` no se compara con Hyprland, porque puede no ser el archivo que cargó.
Idioma: español si `LC_ALL`, `LC_MESSAGES` o `LANG` empiezan por `es`; si no, inglés.

| Código de salida | Significado |
|---|---|
| 0 | Sin errores ni avisos. Puede haber información |
| 1 | Hay al menos un error o un aviso |
| 2 | La app no pudo hacer el análisis (uso incorrecto, sin aislamiento, configuración que no carga) |

Los códigos valen igual para `explain`, limitados a esa combinación. `free` devuelve 0, o 2 si la configuración no se leyó entera.

## Cómo funciona

1. Busca `hyprland.lua` en `$XDG_CONFIG_HOME/hypr` (o `~/.config/hypr`). Si solo hay `hyprland.conf`, explica que 0.57 eliminó ese formato, enlaza la guía oficial y sale con 2. Si están los dos, usa el `.lua`.
2. Se relanza a sí misma dentro de bubblewrap y ejecuta la configuración con un `hl` simulado. Este anota cada `bind`, `unbind` y archivo cargado, con su pila de llamadas.
3. Si Hyprland está abierto, compara el resultado con `hyprctl binds -j`. Si no coinciden, lo dice. Si está cerrado, sigue solo con los archivos.
4. Clasifica y muestra.

**Origen de un atajo:** la primera línea fuera de la función que esté puesta en `hl.bind`. Así se señala el archivo que lo pidió y no el envoltorio de HyDE.

**Misma combinación:** mismos modificadores (sin importar orden, mayúsculas ni alias como `MOD4` y `SUPER`) y misma tecla.
**Mismas condiciones:** mismo submapa, mismas opciones (soltar, pulsación larga, etc.) y mismos dispositivos.

**Aislamiento:** sin red, disco en solo lectura, `/run` y `/tmp` vacíos (sin sockets de la sesión), entorno limpio, sin módulos nativos de Lua, 8 segundos (5 si es un bucle en Lua) y 512 MB como máximo. `os.execute`, `io.popen` y la escritura de archivos no hacen nada y quedan anotados. Quien garantiza el aislamiento es el sistema, no Lua, cuyos bloqueos se pueden esquivar con `debug`: bubblewrap, y Landlock para impedir escribir y ejecutar incluso en tuberías con nombre, que un disco en solo lectura no protege. Si el proceso ignora sus límites, se corta desde fuera a los 10 segundos. Sin bubblewrap o sin Landlock no se ejecuta nada: avisa y sale con 2.

## Diagnósticos

| Código | Situación | Gravedad |
|---|---|---|
| `duplicate` | Misma combinación, condiciones y acción, y Hyprland confirma que está cargada varias veces | Error |
| `duplicate` | Lo mismo, con Hyprland cerrado o sin coincidir | Aviso |
| `conflict` | Misma combinación y condiciones, con acciones distintas o que no se pueden comparar | Aviso |
| `duplicate-cleaned` | Repetido, pero algo lo eliminó antes de terminar (como HyDE) | Información |
| `unbind-no-effect` | No eliminó nada y existe la misma combinación escrita de otra forma | Error |
| `unbind-no-match` | No eliminó nada y no había nada parecido. Si el atajo se define más tarde, lo dice | Aviso |
| `unbind-other-submap` | Eliminó también atajos de otros submapas, aunque lo hiciera un envoltorio | Aviso |
| `unknown-key` | La tecla no existe, como `Enter` en vez de `Return`. Hyprland rechaza el atajo | Error |
| `invalid-combo` | Hyprland rechaza la combinación por otro motivo: sin tecla, tecla repetida o modificador detrás de la tecla | Error |
| `missing-program` | El programa no está en el PATH | Aviso |
| `unverifiable` | Función Lua, o comando con variables, tuberías u otra sintaxis de shell | Información |
| `file-loaded-twice` | Un archivo con atajos se cargó varias veces | Información |
| `live-mismatch` | Los archivos y Hyprland no coinciden | Aviso |
| `config-error` | Error de Lua o memoria agotada. Muestra lo leído hasta ahí | Sale con 2 |
| `limit-reached` | Tiempo o tamaño de salida agotados. Muestra lo leído hasta ahí | Sale con 2 |

- Con condiciones distintas (otro submapa, soltar, pulsación larga, otro dispositivo) la repetición es **intencional**: no se avisa. `explain` sí la muestra.
- Cada error o aviso incluye el cambio propuesto en texto cuando hay uno claro. Nunca se aplica.
- Cuando el origen está en varios archivos, se indica qué archivo carga a cuál.

## Formato JSON

```json
{
  "schema": 1,
  "config": "/home/ana/.config/hypr/hyprland.lua",
  "hyprland": { "running": true, "version": "0.57.2", "matches": true },
  "summary": { "binds": 164, "errors": 1, "warnings": 0, "info": 0 },
  "diagnostics": [
    {
      "code": "duplicate",
      "severity": "error",
      "combo": "SUPER + Return",
      "submap": "",
      "message": "Este atajo está definido 3 veces",
      "suggestion": "Deja solo una de las tres líneas",
      "locations": [
        { "file": "/home/ana/.config/hypr/terminal.lua", "line": 1, "loaded_from": ["/home/ana/.config/hypr/hyprland.lua:1"], "action": "kitty" }
      ]
    }
  ]
}
```

`code`, `severity` (`error`, `warning`, `info`) y los nombres de campo no cambian con el idioma. Añadir campos no sube `schema`; quitarlos o cambiarlos, sí. `explain` añade `binds` y `free` añade `free`. En los dos, `summary` y `diagnostics` se limitan a lo que se preguntó; en `free`, solo a si la configuración no se leyó entera. `version` es `null` si Hyprland está cerrado o no responde (en ese caso, `running` es `true`), y `matches`, si no se comparó.

## Informe para foros

- `$HOME` pasa a `~` y el nombre de usuario se sustituye en el resto del texto.
- De cada comando solo se muestra el programa, sin argumentos: ahí es donde puede haber secretos.
- Fuera de `$HOME`, `/usr` y `/etc`, de cada ruta solo queda el nombre del archivo.
- De los errores de la configuración solo se muestra el lugar, porque el mensaje puede llevar cualquier texto.
- No se incluyen variables de entorno, descripciones de atajos ni nombre del equipo. Los nombres de teclas y submapas sí aparecen.

## Proyecto

Un solo paquete de Rust: `src/lib.rs` es el motor, con los textos comunes en `src/text.rs`; `src/main.rs`, la terminal; `src/gtk/`, la ventana; `src/hl.lua`, el `hl` simulado, incluido en el binario.

Dependencias: `mlua` (Lua 5.5 del sistema), `serde` y `serde_json`. La validación de teclas usa `libxkbcommon`, que Hyprland ya necesita. En el sistema hacen falta `lua` y `bubblewrap`.

```sh
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

**Pruebas:** la clasificación se prueba con datos en memoria. El resto usa configuraciones de ejemplo en `tests/casos/`, ejecutadas con el aislamiento real. Ninguna prueba necesita Hyprland abierto ni toca la configuración del usuario.

**Siempre:** primero la prueba, después el código. **Preguntar antes:** dependencias nuevas, publicar, instalar paquetes. **Nunca:** escribir en la configuración del usuario o ejecutarla fuera del aislamiento.

## Criterios de aceptación

1. Tres `bind` iguales en tres archivos: un `duplicate` con las tres ubicaciones exactas.
2. Un archivo cargado dos veces: `duplicate`, y el mensaje explica la doble carga.
3. `unbind` con otro orden o con `MOD4`: `unbind-no-effect`, con el texto correcto como sugerencia. Con otras mayúsculas o espacios: ningún aviso.
4. Submapas, soltar y pulsación larga: ningún error ni aviso.
5. `unbind` que alcanza otro submapa: `unbind-other-submap`.
6. Un envoltorio como el de HyDE: el origen es el archivo del usuario, y lo que elimina sale como información.
7. Atajos creados en un bucle: todos registrados, con la línea del `bind`.
8. `SUPER + Enter`: `unknown-key` y sugiere `Return`.
9. Programa inexistente: aviso. Comando con tubería o variable: `unverifiable`.
10. Error de sintaxis, bucle infinito en Lua y bucle dentro de una función nativa: mensaje claro, código 2 y menos de 12 segundos.
11. Intento de escribir o lanzar programas: no ocurre nada fuera y queda anotado.
12. Hyprland cerrado: analiza los archivos y lo indica.
13. Solo `hyprland.conf`: mensaje claro y código 2. Los dos archivos: analiza el `.lua`.
14. Con la configuración real del autor: los mismos atajos que `hyprctl binds -j`, cada uno con origen, y ningún duplicado marcado como error o aviso.
15. El informe no contiene el usuario, rutas personales ni argumentos de comandos.
16. Pruebas, clippy y formato pasan, y se enseña la salida.

Todos están comprobados: del 1 al 13 y el 15, con pruebas automáticas; el 14, a mano con la configuración real.

## Límites conocidos

- Si un framework usa una función propia en vez de sustituir `hl.bind`, el origen puede señalar esa función. Se muestra la pila para llegar al archivo del usuario. Sin probar con Omarchy.
- La configuración que dependa de monitores, ventanas o dispositivos no ve la sesión real y puede registrar otros atajos.
- No se siguen los atajos creados después de cargar (eventos, temporizadores o `hyprctl eval`); solo aparecen como `live-mismatch`.
- El PATH es el de la terminal, que puede diferir del de Hyprland.
- Una tecla escrita por código (`code:36`) no se compara con la misma escrita por nombre (`Return`).
- La configuración puede leer los archivos del usuario, como en Hyprland, pero no enviarlos ni modificarlos. Lo que ponga en una tecla o un submapa sí sale en pantalla y en el informe.
- Fuera de `/run` y `/tmp` puede haber sockets que el aislamiento no oculta. Lua no puede abrirlos; haría falta un fallo de memoria en Lua para llegar a ellos.
- Una configuración en `/run` no se puede analizar. Si está suelta en `/tmp`, no ve los archivos de al lado.
- En el informe, el nombre de usuario no se sustituye si forma parte de otra palabra.
- `submap_universal` no se cruza con los atajos de cada submapa.

## Fuera de la versión 1

Aplicar arreglos, `hyprland.conf`, Sway, Niri, keyd y kanata.

## Interfaz gráfica

Una ventana con el mismo motor que la terminal. El centro es un teclado dibujado: se eligen los modificadores en el propio dibujo y cada tecla muestra si está libre, en uso, con avisos o con errores.

- **Programa aparte:** `hyprbind-doctor-gtk`, con GTK 4 y libadwaita. La terminal sigue sin depender de ellos.
- **Teclado:** las letras salen de la distribución que use Hyprland (`input:kb_layout`), con `libxkbcommon`. Las teclas que no están en el dibujo, el ratón y los submapas van en una lista debajo.
- **Problemas:** la misma lista, gravedad y textos que en la terminal. Al elegir uno, se marca su tecla y se ven sus archivos y líneas.
- **Botones:** volver a revisar y copiar el informe sin datos personales.
- **No hace:** modificar la configuración, vigilar cambios en segundo plano ni guardar ajustes.

Terminada significa: el caso guía muestra las tres líneas; los números coinciden con los de la terminal con la configuración real; se usa entera con el teclado; cabe en media pantalla; la ventana no se congela mientras revisa.
