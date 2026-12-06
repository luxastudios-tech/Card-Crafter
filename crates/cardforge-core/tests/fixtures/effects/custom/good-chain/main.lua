return { execute = function(p) cardforge.state.set("hp", (cardforge.state.get("hp") or 0) - p.amount) end }
