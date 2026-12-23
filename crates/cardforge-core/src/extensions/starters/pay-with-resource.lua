-- A payment has two parts: check says whether the cost can be paid (and
-- changes nothing), pay takes the payment. `cost` is a table of element to
-- amount; the settings are in ctx.params.
local function total(cost, ctx)
  local sum = 0
  for _, amount in pairs(cost) do sum = sum + amount end
  return sum * (ctx.params.each or 1)
end

return {
  check = function(cost, ctx)
    local have = cardforge.game.resource(ctx.controller, "{{resource}}") or 0
    local need = total(cost, ctx)
    if have >= need then return true end
    return "This costs " .. need .. " and you have " .. have .. "."
  end,
  pay = function(cost, ctx)
    cardforge.actions.gainResource(ctx.controller, "{{resource}}", -total(cost, ctx))
  end
}
