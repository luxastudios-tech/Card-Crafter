-- A condition only looks at the game. It returns true, or false with the
-- reason shown to the player.
return {
  check = function(params, ctx)
    local cards = {}
    for _, zone in ipairs(cardforge.game.view().zones) do
      if zone.role == "play" then
        for _, card in ipairs(zone.cards or {}) do
          cards[card.controller] = (cards[card.controller] or 0) + 1
        end
      end
    end
    local mine = cards[ctx.controller] or 0
    for player, count in pairs(cards) do
      if player ~= ctx.controller and count >= mine + params.by then return true end
    end
    return { ok = false, reason = "No opponent has " .. params.by .. " more card(s) in play than you." }
  end
}
