#!/usr/bin/env pwsh
#Requires -Version 5.1
<#
.SYNOPSIS
    Compila y ejecuta ODEUG Rust desde cualquier directorio.

.DESCRIPTION
    Equivalente PowerShell de `run.sh`: entra en la carpeta del proyecto y
    ejecuta `cargo run`, reenviando todos los argumentos a Cargo. Por ejemplo,
    para compilar en modo release:

        .\run.ps1 --release

    Los argumentos destinados al juego deben ir después de `--`:

        .\run.ps1 -- --alguna-opcion

    El código de salida de Cargo/juego se conserva al terminar.

.EXAMPLE
    .\run.ps1

.EXAMPLE
    .\run.ps1 --release

.NOTES
    Requiere el toolchain de Rust (`cargo` en el PATH).
#>

$ErrorActionPreference = 'Stop'
# No convertir el código de salida de Cargo/juego en una excepción (PowerShell 7.3+).
$PSNativeCommandUseErrorActionPreference = $false

$scriptDir = if ($PSScriptRoot) {
    $PSScriptRoot
} else {
    Split-Path -Parent $MyInvocation.MyCommand.Path
}

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    Write-Error "No se encontró 'cargo' en el PATH. Instala el toolchain de Rust desde https://rustup.rs/."
    exit 127
}

$exitCode = 0
Push-Location -LiteralPath $scriptDir
try {
    & $cargo.Source run @args
    $exitCode = $LASTEXITCODE
} finally {
    Pop-Location
}

exit $exitCode
