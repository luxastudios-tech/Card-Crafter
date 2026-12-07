-- example.chain-lightning
-- Deals `amount` damage to the chosen card, then jumps to up to `jumps`
-- other cards in the same zone (never the same card twice), dealing one
-- less damage each time. Uses the match's seeded random numbers, so a
-- replay of the match gives the same jumps.
return {
  execute = function(params, ctx)
    local first = ctx.targets[1]
    if first == nil or first.kind ~= "card" then
      cardforge.log("no card to hit")
      return
    end
    local card = cardforge.game.card(first.id)
    if card == nil then return end

    local hit = { [first.id] = true }
    local damage = params.amount
    cardforge.actions.damage(first.id, damage, { field = params.field })
    local names = { card.name }

    -- Other cards in the same zone, controlled by the same player.
    local others = {}
    for _, zone in ipairs(cardforge.game.view().zones) do
      local here = false
      for _, c in ipairs(zone.cards or {}) do
        if c.instance == first.id then here = true end
      end
      if here then
        for _, c in ipairs(zone.cards) do
          if not hit[c.instance] and c.controller == card.controller then table.insert(others, c) end
        end
      end
    end

    for _ = 1, params.jumps do
      damage = damage - 1
      if damage <= 0 or #others == 0 then break end
      local pick = table.remove(others, cardforge.random(1, #others))
      hit[pick.instance] = true
      cardforge.actions.damage(pick.instance, damage, { field = params.field })
      table.insert(names, pick.name)
    end
    cardforge.log("hit " .. table.concat(names, ", "))
  end
}
