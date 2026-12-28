require("framework")
hl.bind("SUPER + J", hl.dsp.exec_cmd("a"))
hl.define_submap("resize", function() hl.bind("SUPER + J", hl.dsp.exec_cmd("b")) end)
