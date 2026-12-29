param([switch]$Installer)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --release --locked --workspace
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    New-Item -ItemType Directory -Force -Path dist/windows | Out-Null
    $files = @("$target/release/wormhole-rs.exe", 'packaging/WormholeRust.vbs', 'README.md', 'VALIDATION.md', '../LICENSE')
    Copy-Item -LiteralPath $files -Destination dist/windows
    Compress-Archive -LiteralPath $files -DestinationPath "dist/wormhole-rs-$version-windows.zip" -Force
    if ($Installer) {
        $compiler = 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
        if (!(Test-Path $compiler)) { $compiler = 'ISCC.exe' }
        & $compiler "/DMyAppVersion=$version" packaging/wormhole-rs.iss
        if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
    }
} finally {
    Pop-Location
}
