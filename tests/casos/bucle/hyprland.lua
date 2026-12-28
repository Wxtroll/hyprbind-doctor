for i = 1, 3 do
  hl.bind("SUPER + " .. i, hl.dsp.focus({ workspace = i }))
end
