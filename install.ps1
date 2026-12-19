param(
    [Parameter(Mandatory = $true)][string]$Binary,
    [string]$InstallDir = $env:DOTRM_INSTALL_DIR
)
$ErrorActionPreference = "Stop"
if (-not $InstallDir) { $InstallDir = Join-Path $HOME ".local\bin" }
$Source = (Resolve-Path -LiteralPath $Binary).Path
$Version = & $Source --version | Select-Object -First 1
if ($LASTEXITCODE -ne 0 -or $Version -notmatch '^dotrm\s+') { throw 'Expected a local DotToRemote binary.' }
New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
$Target = Join-Path $InstallDir "dotrm.exe"
Copy-Item -LiteralPath $Source -Destination $Target -Force
Write-Output "Installed $Target"
