$ErrorActionPreference = 'Stop'

function Invoke-Step {
    param(
        [string]$Label,
        [scriptblock]$Action
    )
    Write-Host "==> $Label" -ForegroundColor Cyan
    & $Action
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Step failed ($LASTEXITCODE): $Label"
        exit $LASTEXITCODE
    }
}

$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
$winlibsBin = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.MSVCRT*\mingw64\bin') -Directory -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
$gnuSelfContained = Join-Path $env:USERPROFILE '.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
$filteredPath = ($env:PATH -split ';' | Where-Object { $_ -and ($_ -ne 'C:\MinGW\bin') }) -join ';'
if ($winlibsBin) {
    $env:PATH = "$cargoBin;$winlibsBin;$gnuSelfContained;$filteredPath"
} else {
    $env:PATH = "$cargoBin;$gnuSelfContained;$filteredPath"
}
$env:CC_x86_64_pc_windows_gnu = 'x86_64-w64-mingw32-gcc.exe'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $env:CARGO_TARGET_DIR -and $repoRoot.Contains(' ')) {
    $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'GazeDesk\target'
}

Write-Host "==> Verifying gazedesk-core has zero tauri/windows dependencies" -ForegroundColor Cyan
$coreTree = cargo tree -p gazedesk-core --edges normal | Out-String
if ($LASTEXITCODE -ne 0) {
    Write-Error "cargo tree -p gazedesk-core failed"
    exit $LASTEXITCODE
}
if ($coreTree -match '(?m)\b(tauri|windows)\b') {
    Write-Error "gazedesk-core MUST NOT depend on tauri or windows!`n$coreTree"
    exit 1
}

Invoke-Step "pnpm.cmd exec tsc --noEmit" { pnpm.cmd exec tsc --noEmit }
Invoke-Step "pnpm.cmd exec tsc -p electron/tsconfig.json --noEmit" { pnpm.cmd exec tsc -p electron/tsconfig.json --noEmit }
Invoke-Step "pnpm.cmd exec eslint ." { pnpm.cmd exec eslint . }
Invoke-Step "pnpm.cmd exec vitest run" { pnpm.cmd exec vitest run }
Invoke-Step "pnpm.cmd run build" { pnpm.cmd run build }

Invoke-Step "cargo fmt --all -- --check" { cargo fmt --all -- --check }
Invoke-Step "cargo clippy --workspace --all-targets -- -D warnings" { cargo clippy --workspace --all-targets -- -D warnings }

if (Get-Command cargo-nextest -ErrorAction SilentlyContinue) {
    Invoke-Step "cargo nextest run --workspace" { cargo nextest run --workspace }
} else {
    Invoke-Step "cargo test --workspace" { cargo test --workspace }
}

Invoke-Step "node tools/build-native.mjs" { node tools/build-native.mjs }
Invoke-Step "node tools/build-electron.mjs" { node tools/build-electron.mjs }

if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
    Invoke-Step "cargo deny check" { cargo deny check }
}

Write-Host "ALL CHECKS PASSED" -ForegroundColor Green
