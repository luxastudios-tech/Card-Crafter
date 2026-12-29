# Verifies a standalone game export end to end on a Windows machine:
#   1. the demo game, packed with the release CardForge Player, unpacks and
#      runs: it stays closed until the terms are agreed to, then installs
#      its own game and opens straight into it
#   2. a player's deck survives deleting the folder and unpacking a newer
#      version from the same publisher, which updates the game and, with
#      the same terms, does not ask again
#   3. a "newer version" signed by another publisher is refused
# Run from the repository root after building the Player in release mode
# (`npm run build:player`, or `npx tauri build --no-bundle` in crates/cardforge-player).
$ErrorActionPreference = "Stop"

$player = Resolve-Path "target/release/cardforge-player.exe"
$work = Join-Path $env:RUNNER_TEMP "cardforge-standalone-check"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory -Force -Path $work | Out-Null
$dataRoot = Join-Path $work "player-data"
$env:CARDFORGE_PLAYER_DATA_ROOT = $dataRoot
$logs = Join-Path $dataRoot "logs"
$gameId = "demo.five-realms"

function Publish-Demo([string]$out, [string]$version, [string]$keyDir) {
  $cargoArgs = @("run", "-q", "-p", "cardforge-core", "--example", "publish_demo", "--", $out, $version)
  if ($keyDir) { $cargoArgs += $keyDir }
  $cargoArgs += @("--pack", $player.Path)
  & cargo @cargoArgs | Out-Host
  if ($LASTEXITCODE -ne 0) { throw "publish_demo $version failed" }
  $zip = Get-ChildItem (Join-Path $out "*-windows.zip") | Select-Object -First 1
  if (-not $zip) { throw "no standalone zip was written for $version" }
  return $zip.FullName
}

function Unpack([string]$zip, [string]$dest) {
  if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
  Expand-Archive $zip -DestinationPath $dest -Force
  $exe = Join-Path $dest "Five Realms/Five Realms.exe"
  if (-not (Test-Path $exe)) {
    Get-ChildItem $dest -Recurse | Select-Object -First 30 | Format-Table FullName
    throw "Five Realms.exe not found in the unpacked zip"
  }
  if (-not (Test-Path (Join-Path $dest "Five Realms/builtin/effects/debug-log/effect.json"))) { throw "official effects missing from the zip" }
  return $exe
}

function Log-Text {
  if (-not (Test-Path $logs)) { return "" }
  return (Get-Content (Join-Path $logs "*") -Raw) -join "`n"
}

# Runs the program until the log shows $pattern, or fails after $seconds.
function Run-Until([string]$exe, [string]$pattern, [int]$seconds = 60) {
  $proc = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -PassThru
  $deadline = (Get-Date).AddSeconds($seconds)
  $seen = $false
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Seconds 2
    if ((Log-Text) -match $pattern) { $seen = $true; break }
    if ($proc.HasExited) { throw "$exe exited early with code $($proc.ExitCode)" }
  }
  if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
  Start-Sleep -Seconds 2
  return $seen
}

# Nobody can click "I agree" here, so the agreement is written for them.
function Agree([string]$out) {
  $game = (Get-ChildItem (Join-Path $out "*.cfgame") | Select-Object -First 1).FullName
  & cargo run -q -p cardforge-core --example agree_for_check -- (Join-Path $dataRoot "data") $game | Out-Host
  if ($LASTEXITCODE -ne 0) { throw "agreeing to the terms failed" }
}

function Installed-Version {
  $f = Join-Path $dataRoot "data/games/$gameId/installed.json"
  if (-not (Test-Path $f)) { return $null }
  return (Get-Content $f -Raw | ConvertFrom-Json).version
}

Write-Host "== Pack the demo game, version 1.0.0"
$keyDir = Join-Path $work "key"
$zip1 = Publish-Demo (Join-Path $work "v1") "1.0.0" $keyDir
Write-Host "Zip: $zip1 ($([math]::Round((Get-Item $zip1).Length / 1MB, 1)) MB)"
$exe1 = Unpack $zip1 (Join-Path $work "unpacked-v1")

Write-Host "== Nothing is installed or opened before the terms are agreed to"
if (Run-Until $exe1 "game opened" 20) { throw "the game opened although nobody agreed to the terms" }
if ((Log-Text) -notmatch "Player started") { throw "the standalone game did not start" }
if (Installed-Version) { throw "the game was installed although nobody agreed to the terms" }

Write-Host "== With the agreement, the first run installs the game and opens it"
Agree (Join-Path $work "v1")
if (-not (Run-Until $exe1 "game opened id=$gameId version=1.0.0")) { Write-Host (Log-Text); throw "the standalone game did not open within 60 seconds" }
if ((Installed-Version) -ne "1.0.0") { throw "installed version is $(Installed-Version), expected 1.0.0" }
if ((Resolve-Path $dataRoot).Path.StartsWith((Split-Path $exe1), "OrdinalIgnoreCase")) { throw "player data was written inside the unpacked folder" }

# A deck of the player's own, as the Player saves it.
$decks = Join-Path $dataRoot "data/decks"
New-Item -ItemType Directory -Force -Path $decks | Out-Null
$deckFile = Join-Path $decks "$gameId.json"
Set-Content -Path $deckFile -Value '{"decks":[{"id":"ci-deck","name":"CI deck","description":"","cards":[],"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}]}'

Write-Host "== Delete the folder, unpack 1.1.0 from the same publisher"
Remove-Item (Join-Path $work "unpacked-v1") -Recurse -Force
$zip2 = Publish-Demo (Join-Path $work "v2") "1.1.0" $keyDir
$exe2 = Unpack $zip2 (Join-Path $work "unpacked-v2")
if (-not (Run-Until $exe2 "game opened id=$gameId version=1.1.0")) { Write-Host (Log-Text); throw "the update did not open within 60 seconds" }
if ((Installed-Version) -ne "1.1.0") { throw "installed version is $(Installed-Version), expected 1.1.0" }
if (-not (Select-String -Path $deckFile -Pattern "CI deck" -Quiet)) { throw "the player's deck was lost in the update" }

Write-Host "== A 1.2.0 signed by another publisher is refused"
$zip3 = Publish-Demo (Join-Path $work "v3") "1.2.0" (Join-Path $work "other-key")
# Agree to its terms too, so that only the publisher check can refuse it.
Agree (Join-Path $work "v3")
$exe3 = Unpack $zip3 (Join-Path $work "unpacked-v3")
if (Run-Until $exe3 "version=1.2.0" 30) { throw "a game from another publisher was installed" }
if ((Installed-Version) -ne "1.1.0") { throw "installed version changed to $(Installed-Version)" }
if (-not (Select-String -Path $deckFile -Pattern "CI deck" -Quiet)) { throw "the player's deck was lost" }

Write-Host "Standalone check passed: the zip runs on its own, updates keep players' decks, and only the same publisher can update."
