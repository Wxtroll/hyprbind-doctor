# 001: Ejecutar la configuración con un `hl` simulado

Estado: aceptada · 2026-12-28

**Contexto:** `hyprctl binds -j` no da archivo, línea ni comando. La configuración en Lua tiene bucles, variables y `require`.

**Decisión:** ejecutarla con un `hl` simulado que anota cada llamada, dentro de bubblewrap, y comparar con `hyprctl`.

**Alternativas:** buscar texto en los archivos (falla con bucles y variables); cargarla en otro Hyprland (no da el origen).

**Consecuencias:** se ejecuta código del usuario, así que sin aislamiento no hay análisis. En la fase 0 reprodujo 164 de 164 atajos, en el mismo orden.
