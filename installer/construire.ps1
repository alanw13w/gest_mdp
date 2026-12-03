# Construit l'assistant d'installation de Gest MDP.
#
#   powershell -ExecutionPolicy Bypass -File installer\construire.ps1
#
# 1. compile l'exe optimisé (cargo build --release) ;
# 2. lit la version dans Cargo.toml ;
# 3. compile installer\gest_mdp.iss avec Inno Setup 6
#    (winget install JRSoftware.InnoSetup).
# Résultat : target\installateur\Gest-MDP-setup.exe

$ErrorActionPreference = 'Stop'
$racine = Split-Path -Parent $PSScriptRoot

$cargo = Get-Content (Join-Path $racine 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'Version introuvable dans Cargo.toml' }
$version = $Matches[1]

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 introuvable : winget install JRSoftware.InnoSetup' }

Write-Host "Gest MDP $version : compilation release…"
Push-Location $racine
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build --release a échoué' }
} finally {
    Pop-Location
}

Write-Host 'Assistant d''installation…'
& $iscc /Q "/DAppVersion=$version" (Join-Path $PSScriptRoot 'gest_mdp.iss')
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup a échoué' }

$setup = Join-Path $racine 'target\installateur\Gest-MDP-setup.exe'
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash
$taille = [math]::Round((Get-Item $setup).Length / 1MB, 1)
Write-Host "Prêt : $setup ($taille Mo)"
Write-Host "SHA-256 : $hash"
