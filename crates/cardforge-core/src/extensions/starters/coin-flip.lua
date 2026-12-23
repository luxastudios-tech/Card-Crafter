-- cardforge.random uses the match's own random numbers, so watching a match
-- again gives the same result.
return {
  execute = function(params, ctx)
    local opponent = 1 - ctx.controller -- for games with two players
    if cardforge.random(1, 2) == 1 then
      cardforge.log("heads")
      cardforge.actions.draw(ctx.controller, params.count)
    else
      cardforge.log("tails")
      cardforge.actions.draw(opponent, params.count)
    end
  end
}
