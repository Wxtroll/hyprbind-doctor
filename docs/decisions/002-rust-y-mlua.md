# 002: Rust con mlua

Estado: aceptada · 2026-12-28

**Contexto:** el simulador es Lua en cualquier caso; faltaba elegir el lenguaje del motor y la terminal.

**Decisión:** Rust, con `mlua` enlazado al Lua 5.5 del sistema, el mismo que usa Hyprland. El autor quiere aprender Rust con el proyecto.

**Alternativas:** Python lanzando el `lua` del sistema. Menos código y sin compilación, pero no cumple ese objetivo.

**Consecuencias:** si Hyprland cambia de versión de Lua, hay que cambiar la opción `lua55` de `mlua` y recompilar.
