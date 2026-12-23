-- execute runs when a card uses this effect.
--   params  the settings you added, as set on the card
--   ctx     who uses it (ctx.controller), on what (ctx.targets), from which
--           card (ctx.source)
return {
  execute = function(params, ctx)
    cardforge.log("used by player " .. ctx.controller + 1 .. " on " .. #ctx.targets .. " target(s)")
  end
}
