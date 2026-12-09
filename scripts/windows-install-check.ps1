# Verifies the NSIS installer end to end on a Windows machine:
#   1. silent per-user install
#   2. first launch creates settings and logs OUTSIDE the install folder
#   3. CardForge Player is installed with it, for standalone exports
#   4. a user project survives a reinstall (update) and an uninstall
# Run from the repository root after `npm run build:installer`.
$ErrorActionPreference = "Stop"

$installer = Get-ChildItem "target/release/bundle/nsis/*-setup.exe" | Select-Object -First 1
if (-not $installer) { throw "installer not found; run 'npm run build:installer' first" }
Write-Host "Installer: $($installer.FullName)"

$installDir = Join-Path $env:LOCALAPPDATA "CardForge"
$dataRoot = Join-Path $env:RUNNER_TEMP "cardforge-install-check"
if (Test-Path $dataRoot) { Remove-Item $dataRoot -Recurse -Force }
$env:CARDFORGE_DATA_ROOT = $dataRoot

function Install-CardForge {
  $p = Start-Process -FilePath $installer.FullName -ArgumentList "/S" -Wait -PassThru
  if ($p.ExitCode -ne 0) { throw "installer exited with $($p.ExitCode)" }
  if (-not (Test-Path (Join-Path $installDir "cardforge-app.exe"))) {
    Get-ChildItem $installDir -Recurse | Select-Object -First 30 | Format-Table FullName
    throw "cardforge-app.exe not found in $installDir"
  }
}

function Start-And-Stop {
  $exe = Join-Path $installDir "cardforge-app.exe"
  $proc = Start-Process -FilePath $exe -PassThru
  $deadline = (Get-Date).AddSeconds(45)
  $started = $false
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Seconds 2
    $logs = Join-Path $dataRoot "logs"
    if (Test-Path $logs) {
      if (Select-String -Path (Join-Path $logs "*") -Pattern "CardForge started" -Quiet) { $started = $true; break }
    }
    if ($proc.HasExited) { throw "CardForge exited early with code $($proc.ExitCode)" }
  }
  if (-not $started) { throw "CardForge did not report a successful start within 45 seconds" }
  Stop-Process -Id $proc.Id -Force
  Start-Sleep -Seconds 2
}

Write-Host "== Install"
Install-CardForge
Write-Host "== First launch"
Start-And-Stop
$config = Join-Path $dataRoot "config/config.json"
if (-not (Test-Path $config)) { throw "settings file was not created at $config" }
if ((Resolve-Path $config).Path.StartsWith($installDir, "OrdinalIgnoreCase")) { throw "settings were written inside the install folder" }
if (-not (Test-Path (Join-Path $installDir "resources/builtin/effects/debug-log/effect.json")) -and
    -not (Test-Path (Join-Path $installDir "builtin/effects/debug-log/effect.json"))) {
  Get-ChildItem $installDir -Recurse | Select-Object -First 40 | Format-Table FullName
  throw "official effects were not installed"
}

# CardForge Player ships inside CardForge, for standalone game exports.
if (-not (Test-Path (Join-Path $installDir "resources/player/cardforge-player.exe")) -and
    -not (Test-Path (Join-Path $installDir "player/cardforge-player.exe"))) {
  Get-ChildItem $installDir -Recurse | Select-Object -First 40 | Format-Table FullName
  throw "CardForge Player was not installed"
}

# Simulate a user project inside the user data folder.
$project = Join-Path $dataRoot "Documents/CardForge/Projects/Kept Game"
New-Item -ItemType Directory -Force -Path $project | Out-Null
Set-Content -Path (Join-Path $project "marker.txt") -Value "user content"

Write-Host "== Reinstall over the top (update)"
Install-CardForge
Start-And-Stop
if (-not (Test-Path (Join-Path $project "marker.txt"))) { throw "user project lost during reinstall" }

Write-Host "== Uninstall"
$uninstaller = Join-Path $installDir "uninstall.exe"
$p = Start-Process -FilePath $uninstaller -ArgumentList "/S" -Wait -PassThru
Start-Sleep -Seconds 5
if (Test-Path (Join-Path $installDir "cardforge-app.exe")) { throw "uninstall left the program behind" }
if (-not (Test-Path (Join-Path $project "marker.txt"))) { throw "uninstall removed user projects" }
if (-not (Test-Path $config)) { throw "uninstall removed user settings" }
Write-Host "Install check passed: user data lives outside the install folder and survives reinstall and uninstall."
