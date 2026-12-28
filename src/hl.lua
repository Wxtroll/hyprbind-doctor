-- `hl` simulado: se ejecuta dentro del aislamiento, antes que la configuración.
-- Anota cada llamada como una línea JSON. Recibe de Rust:
--   entry       ruta de hyprland.lua
--   write_line  escribe una línea en la salida
--   valid_keys  dice si Hyprland aceptaría una combinación
local entry, write_line, valid_keys = ...
local getinfo = debug.getinfo
local real_open, real_loadfile, real_require = io.open, loadfile, require

local function json(v)
  local t = type(v)
  if t == "table" then
    local p, n = {}, 0
    for _ in pairs(v) do n = n + 1 end
    if n == #v then
      for i, x in ipairs(v) do p[i] = json(x) end
      return "[" .. table.concat(p, ",") .. "]"
    end
    for k, x in pairs(v) do p[#p + 1] = json(tostring(k)) .. ":" .. json(x) end
    table.sort(p) -- mismo contenido, mismo texto
    return "{" .. table.concat(p, ",") .. "}"
  elseif t == "boolean" or math.type(v) == "integer" then
    return tostring(v)
  end
  return '"' .. tostring(v):gsub('[%c"\\]', function(c) return ("\\u%04x"):format(c:byte()) end) .. '"'
end
local function emit(ev) write_line(json(ev)) end

-- Pila de llamadas -------------------------------------------------------
local hl = {}
local mock_bind

-- Devuelve la pila desde quien pidió el atajo y si la llamada pasó por una
-- función que sustituye a hl.bind. Esa función y lo que haya debajo se omiten.
local function origin()
  local chain, wrapped = {}, false
  for level = 3, 60 do
    local i = getinfo(level, "Slf")
    if not i then break end
    if i.func == hl.bind and i.func ~= mock_bind then
      chain, wrapped = {}, true
    elseif i.source:sub(1, 1) == "@" then
      chain[#chain + 1] = { file = i.source:sub(2), line = i.currentline }
    end
  end
  return chain, wrapped
end

-- Acciones ---------------------------------------------------------------
local Disp = { __name = "HL.Dispatcher" }
Disp.__call = function() return {} end
Disp.__tostring = function(d) return "HL.Dispatcher(" .. d.path .. ")" end
local function namespace(path)
  return setmetatable({}, {
    __index = function(t, k)
      local v = namespace(path == "" and k or path .. "." .. k); rawset(t, k, v); return v
    end,
    __call = function(_, a, ...) return setmetatable({ path = path, arg = a, extra = json({ ... }) }, Disp) end,
  })
end
local function describe(a)
  if getmetatable(a) == Disp then
    return { kind = a.path, arg = type(a.arg) == "string" and a.arg or a.arg ~= nil and json(a.arg) or "", extra = a.extra }
  end
  return { kind = "function", arg = tostring(a), extra = "" } -- la dirección distingue funciones
end

-- Atajos -----------------------------------------------------------------
local function display(s) return (s:gsub("%s", ""):lower()) end

local FLAGS = { "locked", "release", "click", "drag", "long_press", "repeating", "non_consuming", "auto_consuming",
  "transparent", "ignore_mods", "dont_inhibit", "submap_universal", "mouse", "allow_input_capture" }
local live, next_id, submap = {}, 0, ""

local function without(gone)
  local keep, ids = {}, {}
  for _, b in ipairs(live) do
    if gone(b) then ids[#ids + 1] = b.id else keep[#keep + 1] = b end
  end
  live = keep
  return ids
end

mock_bind = function(keys, action, opts)
  local at = origin()
  if type(keys) ~= "string" then
    return emit { ev = "error", msg = "hl.bind: la combinación debe ser un texto", at = at }
  end
  if not valid_keys(keys) then return emit { ev = "rejected", keys = keys, at = at } end
  opts = type(opts) == "table" and opts or {}
  local flags = {}
  for _, f in ipairs(FLAGS) do if opts[f] then flags[#flags + 1] = f end end
  next_id = next_id + 1
  local b = { ev = "bind", id = next_id, keys = keys, submap = submap, flags = flags,
    device = opts.device and json(opts.device) or "", desc = tostring(opts.description or opts.desc or ""),
    action = describe(action), at = at }
  live[#live + 1] = b
  emit(b)

  local handle = {}
  function handle.remove()
    emit { ev = "unbind", keys = keys, submap = submap, removed = without(function(x) return x == b end),
      by_handle = true, wrapped = false, at = (origin()) }
  end
  handle.unbind = handle.remove
  function handle.set_enabled() end
  function handle.is_enabled() return true end
  return handle
end
hl.bind = mock_bind

function hl.unbind(keys)
  local at, wrapped = origin()
  if type(keys) ~= "string" then return end
  local wanted = display(keys)
  local removed = without(function(b) return keys == "all" or display(b.keys) == wanted end)
  emit { ev = "unbind", keys = keys, submap = submap, removed = removed, by_handle = false, wrapped = wrapped, at = at }
end

function hl.define_submap(name, reset, fn)
  local prev = submap
  submap = name
  local ok, err = pcall(fn or reset)
  submap = prev
  if not ok then emit { ev = "error", msg = "hl.define_submap: " .. tostring(err), at = (origin()) } end
end

-- Resto de la API: no hace nada, y lo que lee el estado de la sesión no devuelve nada.
local config = {}
function hl.config(t)
  local function walk(p, x) for k, v in pairs(x) do
    if type(v) == "table" then walk(p .. k .. ".", v) end
    config[p .. k] = v
  end end
  walk("", t)
end
function hl.get_config(k) return config[k] end
function hl.version() return "0.57.2" end
function hl.on() return namespace("sub") end
function hl.timer() return namespace("timer") end
hl.dsp = namespace("")
hl.layout, hl.notification, hl.plugin = namespace("layout"), namespace("notification"), namespace("plugin")
setmetatable(hl, { __index = function(_, k)
  return function()
    if k:match("^get_.*s$") then return {} end
    if k:match("^get_") or k:match("^is_") then return nil end
    return namespace(k)
  end
end })
_G.hl = hl

-- Archivos ---------------------------------------------------------------
local function loaded(path) emit { ev = "file", path = path, at = (origin()) } end
local function track(name) -- dofile/loadfile
  local f = _G[name]
  _G[name] = function(p, ...) if p then loaded(p) end; return f(p, ...) end
end
track("dofile"); track("loadfile")
local searcher = package.searchers[2]
package.searchers = { package.searchers[1], function(name)
  local f, path = searcher(name)
  if type(f) == "function" then loaded(path) end
  return f, path
end } -- sin módulos nativos (.so)
package.loadlib = nil
package.path = entry:match("^(.*)/") .. "/?.lua;" .. entry:match("^(.*)/") .. "/?/init.lua;" .. package.path

-- Convierte un error de Lua en mensaje y lugar. Lua recorta las rutas largas en
-- sus mensajes, así que el lugar sale de la pila o del nombre del módulo.
local function ends_with(path, short)
  short = short:gsub("^%.%.%.", "")
  return path:sub(-#short) == short
end
local function failure(raw)
  local at = origin()
  local msg = tostring(raw)
  local file, line, rest = msg:match("error loading module '.-' from file '(.-)':\n%s*[^\n]-:(%d+): (.*)$")
  if file then
    table.insert(at, 1, { file = file, line = math.tointeger(line) })
    return { raw = raw, msg = rest, at = at }
  end
  local short, where, text = msg:match("^([^\n']-):(%d+): (.*)$")
  local first = at[1]
  if first and short and math.tointeger(where) == first.line
    and ends_with(first.file, short) then
    msg = text -- el lugar ya se muestra aparte
  end
  return { raw = raw, msg = msg, at = at }
end

-- Hyprland anota el error de un require y sigue; solo falla si no existe.
function _G.require(name)
  local r = table.pack(xpcall(real_require, failure, name))
  if r[1] then return table.unpack(r, 2, r.n) end
  local e = type(r[2]) == "table" and r[2] or { raw = r[2], msg = tostring(r[2]), at = {} }
  if tostring(e.raw):match("^module '.-' not found") then error(e.raw, 0) end
  emit { ev = "error", msg = e.msg, at = e.at }
  return {}
end

-- Efectos externos -------------------------------------------------------
local function blocked(what)
  return function(c) emit { ev = "blocked", what = what, arg = tostring(c), at = (origin()) }; return nil, "bloqueado", 1 end
end
os.execute, io.popen, os.remove, os.rename, os.tmpname = blocked "os.execute", blocked "io.popen", blocked "os.remove",
  blocked "os.rename", blocked "os.tmpname"
os.exit = function() error("os.exit bloqueado", 2) end
io.open = function(p, mode)
  if type(mode) == "string" and mode:match("[wa+]") then return blocked("io.open")(p) end
  return real_open(p, mode)
end
-- Un archivo que acepta todo y no escribe nada.
local null = setmetatable({}, { __index = function() return function(self) return self end end })
io.output = function(p) if p then blocked("io.output")(p) end; return null end
io.stdout, io.stderr = null, null
io.write = function() return null end
print = function() end
debug.sethook, debug.gethook = nil, nil

-- Ejecución --------------------------------------------------------------
emit { ev = "file", path = entry, at = {} }
local f, err = real_loadfile(entry)
local e
if f then
  local ok
  ok, e = xpcall(f, failure)
  if ok then e = nil end
else -- error de sintaxis
  local line, msg = err:match("^[^\n]-:(%d+): (.*)$")
  e = { msg = msg or err, at = { line and { file = entry, line = math.tointeger(line) } } }
end
if e then
  if type(e) ~= "table" then e = { msg = tostring(e), at = {} } end -- sin memoria no hay pila
  emit { ev = "error", msg = e.msg, at = e.at }
end
emit { ev = "end" }
