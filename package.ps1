$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$shortSha = (git rev-parse --short=7 HEAD).Trim()
$env:RAFX_BUILD_ID = "nvidia-$shortSha-rt-mesh-experimental"
cargo build --release --locked -p rafx
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$stage = Join-Path $PSScriptRoot ("target\bundle-nvidia-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item "target\release\rafx.exe" $stage
Copy-Item "sdk\D3D12" $stage -Recurse
Copy-Item "sdk\sdl\SDL3.dll" $stage
foreach ($dll in "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll") {
    $from = Join-Path $env:SystemRoot "System32\$dll"
    if (Test-Path $from) { Copy-Item $from $stage }
}
$previous = $env:RAFX_RUNTIME_DIR
try {
    $env:RAFX_RUNTIME_DIR = $stage
    cargo build --release --locked -p rafx-launcher
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    $env:RAFX_RUNTIME_DIR = $previous
}
New-Item -ItemType Directory -Path "dist" -Force | Out-Null
Copy-Item "target\release\rafx-launcher.exe" "dist\RAFx-NVIDIA-RT-Mesh-Experimental.exe"
Get-FileHash "dist\RAFx-NVIDIA-RT-Mesh-Experimental.exe", (Join-Path $stage "rafx.exe")
