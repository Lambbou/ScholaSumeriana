# Produit l'installeur sous Windows. Il faut Rust et NSIS 3 (winget install NSIS.NSIS).
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$build = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $makensis) { throw "NSIS est introuvable. Installez-le : winget install NSIS.NSIS" }

cargo build --manifest-path "$root\Cargo.toml" --release --locked
if ($LASTEXITCODE) { throw "La compilation a échoué." }

$output = "$build\schola-sumeriana-$version-installation.exe"
Push-Location $PSScriptRoot
try {
    & $makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "-DBINARY=$build\release\schola-sumeriana.exe" "-DOUTPUT=$output" schola-sumeriana.nsi
    if ($LASTEXITCODE) { throw "NSIS a échoué." }
} finally {
    Pop-Location
}
Write-Host "Installeur : $output"
