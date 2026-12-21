param([string]$Version = '')
$ErrorActionPreference = 'Stop'
$sonvyrRoot = Split-Path $PSScriptRoot -Parent
Push-Location $sonvyrRoot
try {
    if (!$Version) {
        $metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0) { throw 'Cannot read package version.' }
        $Version = $metadata.packages[0].version
    }
    $sonvyrRuntimeDirectories = @(
        Get-Item -Path "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC143.CRT" -ErrorAction SilentlyContinue
        Get-Item -Path "${env:ProgramFiles}\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC143.CRT" -ErrorAction SilentlyContinue
    )
    $sonvyrRuntime = $sonvyrRuntimeDirectories | Sort-Object FullName -Descending | Select-Object -First 1
    if (!$sonvyrRuntime) { throw 'Visual C++ x64 redistributable files were not found in Visual Studio.' }
    foreach ($sonvyrLibrary in @('vcruntime140.dll', 'vcruntime140_1.dll')) {
        Copy-Item -LiteralPath (Join-Path $sonvyrRuntime.FullName $sonvyrLibrary) -Destination (Join-Path $sonvyrRoot "target\release\$sonvyrLibrary") -Force
    }
    $sonvyrNsis = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'
    & $sonvyrNsis "/DVERSION=$Version" installer/Sonvyr.nsi
    if ($LASTEXITCODE -ne 0) { throw 'NSIS packaging failed.' }
} finally { Pop-Location }
