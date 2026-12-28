-- Como HyDE: sustituye hl.bind y elimina el atajo anterior con las mismas teclas.
local original, vistos = hl.bind, {}
hl.bind = function(keys, action, opts)
  if vistos[keys] then hl.unbind(vistos[keys]) end
  vistos[keys] = keys
  local handle = original(keys, action, opts)
  return handle
end
