-- cardforge.debug-log: writes a message to the game log.
return {
  execute = function(params)
    cardforge.log(params.message)
  end
}
