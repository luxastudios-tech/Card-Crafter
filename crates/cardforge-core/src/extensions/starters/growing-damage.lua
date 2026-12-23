-- Deals `amount` damage to each target, plus one for each card in your hand.
return {
  execute = function(params, ctx)
    local inHand = cardforge.game.count("{{hand}}", ctx.controller)
    local damage = params.amount + inHand
    cardforge.actions.damage(ctx.targets, damage, { field = "{{field}}" })
    cardforge.log("dealt " .. damage .. " (" .. inHand .. " from cards in hand)")
  end
}
