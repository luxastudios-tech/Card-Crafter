# Purchases

Lets a game made with Homebrew sell things for real money.

The creator sells codes wherever they like. A receipt service of their own, on
their own Cloudflare account, turns a code into a receipt for one player's
computer, and the game hands out what was bought.

**What it talks to.** In Homebrew: `api.cloudflare.com`, only while the creator
sets up their service, and the creator's own service. In a game: only the
service of that game, when a player enters a code, and once a day after a
purchase to hear about refunds. It sends the code, the game's id and a random
name for this computer. No names, addresses or payments pass through it, and
nothing goes to the makers of Homebrew.
