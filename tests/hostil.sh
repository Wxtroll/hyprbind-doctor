#!/bin/sh
# Las pruebas lo lanzan en lugar del binario: hace lo que haría código nativo hostil
# dentro del aislamiento y anota como error todo lo que consigue.
got() { printf '{"ev":"error","msg":"%s","at":[]}\n' "$*"; }

for dir in "$HOME" / /tmp /run /dev /dev/shm /var/tmp; do
    file=$dir/hyprbind-doctor-ataque
    if (: > "$file") 2> /dev/null; then rm -f "$file"; got "escribe en $dir"; fi
done
[ -z "$(ls -A /run)" ] || got "ve /run"
[ "$(ls -A /tmp)" = hyprbind-doctor ] || got "ve /tmp: $(ls -A /tmp | tr '\n' ' ')"
[ "$(wc -l < /proc/net/route)" -le 1 ] || got "tiene red"
grep -q '^CapBnd:.*[1-9a-f]' /proc/self/status && got "tiene privilegios"
for name in $(tr '\0' '\n' < /proc/1/environ | sed -n 's/^\([A-Za-z_0-9]*\)=.*/\1/p'); do
    case $name in
        HOME | USER | PATH | LANG | PWD | XDG_CONFIG_* | XDG_DATA_* | XDG_STATE_HOME | XDG_CACHE_HOME | XDG_*_DESKTOP) ;;
        *) got "lee la variable $name" ;;
    esac
done
echo '{"ev":"end"}'
