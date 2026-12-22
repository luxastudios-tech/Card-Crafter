-- Looks at the whole board and changes every enemy card in play.
return {
  execute = function(params, ctx)
    local enemies = {}
    for _, zone in ipairs(cardforge.game.view().zones) do
      if zone.role == "play" then
        for _, card in ipairs(zone.cards or {}) do
          if card.controller ~= ctx.controller and not card.hidden then
            table.insert(enemies, card.instance)
          end
        end
      end
    end
    if #enemies == 0 then
      cardforge.log("there is no enemy card in play")
      return
    end
    cardforge.actions.modify(enemies, "{{field}}", params.amount, "endOfTurn")
    cardforge.log("changed " .. #enemies .. " enemy card(s)")
  end
}
