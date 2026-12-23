-- cardforge.state keeps numbers, words and yes/no values for the whole match.
return {
  execute = function(params, ctx)
    local key = "used by player " .. ctx.controller
    local uses = (cardforge.state.get(key) or 0) + 1
    cardforge.state.set(key, uses)
    local gain = math.min(uses, params.most)
    cardforge.actions.gainResource(ctx.controller, "{{resource}}", gain)
    cardforge.log("use " .. uses .. ": gained " .. gain)
  end
}
