# Use a clean staging directory even when the local editor has custom artwork.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $stage = Join-Path $target ("package." + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path (Join-Path $stage 'assets') -Force | Out-Null
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    $exe = Join-Path $stage 'OrbitCard.exe'
    Copy-Item -LiteralPath (Join-Path $target 'release/orbit-card.exe') -Destination $exe
    Copy-Item -LiteralPath README.md,example.json,LICENSE,assets/OFL.txt -Destination $stage
    Copy-Item -LiteralPath assets/ARTWORK.md -Destination (Join-Path $stage 'assets')
    & $exe --render (Join-Path $stage 'example.json') (Join-Path $stage 'Example.png') | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Example export failed' }
    $arch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
    $archive = "OrbitCard-$version-Windows-$arch.zip"
    New-Item -ItemType Directory -Path dist -Force | Out-Null
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath "dist/$archive" -Force
    Write-Output "Created dist/$archive"
} finally {
    Pop-Location
}
