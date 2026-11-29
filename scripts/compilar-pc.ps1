# Compila la app de PC y la deja en dist\mandopc.exe
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    cargo build --release -p mandopc
    if ($LASTEXITCODE -ne 0) { throw 'Fallo la compilacion' }
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item target\release\mandopc.exe dist\ -Force
    $mb = [math]::Round((Get-Item dist\mandopc.exe).Length / 1MB, 1)
    Write-Host "Listo: dist\mandopc.exe ($mb MB)"
}
finally {
    Pop-Location
}
