# Builds the release exe and wraps it in an installer, in target\installer. Needs Inno Setup 6.
$ErrorActionPreference = 'Stop'

$iscc = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 was not found. Install it with: winget install JRSoftware.InnoSetup' }

# From the repository, for cargo to read .cargo\config.toml: it links the C runtime into the exe.
Push-Location (Split-Path $PSScriptRoot)
try {
    $target = (cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json).target_directory
    if ($LASTEXITCODE) { throw 'cargo metadata failed.' }
    cargo build --release --locked -p colet
    if ($LASTEXITCODE) { throw 'The build failed. If colet.exe could not be replaced, close the Colet running from it.' }
    & $iscc /Qp "/DExe=$target\release\colet.exe" "/O$target\installer" "$PSScriptRoot\colet.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup failed.' }
    Get-ChildItem "$target\installer\colet-*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
}
finally {
    Pop-Location
}
