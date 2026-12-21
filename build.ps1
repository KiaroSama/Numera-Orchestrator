#Requires -Version 7.2
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Use Windows to build the desktop executable.' }
Push-Location -LiteralPath $PSScriptRoot
try {
    cargo build --locked --release --bin numera-orchestrator
    if ($LASTEXITCODE) { throw "Cargo failed with exit code $LASTEXITCODE." }
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not locate the Cargo target directory.' }
    $built = Join-Path $metadata.target_directory 'release/numera-orchestrator.exe'
    $destination = Join-Path $PSScriptRoot 'bin/Numera Orchestrator.exe'
    $null = New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination)
    $source = Get-Item -LiteralPath $built
    if ($source.Length -eq 0 -or $source.VersionInfo.ProductName -ne 'Numera Orchestrator') {
        throw 'Unexpected executable metadata.'
    }
    $digest = (Get-FileHash -LiteralPath $built).Hash
    Copy-Item -LiteralPath $built -Destination $destination -Force
    if ((Get-FileHash -LiteralPath $destination).Hash -ne $digest) { throw 'Executable verification failed.' }
    Write-Output "Built $destination ($digest)"
}
finally {
    Pop-Location
}
