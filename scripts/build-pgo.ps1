param(
    [string]$TargetCpu = 'native',
    [int]$ProfileDepth = 10,
    [string]$OutExe = ''
)

$ErrorActionPreference = 'Stop'

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot '..')
if (-not $OutExe) {
    $OutExe = Join-Path $repoRoot 'target\release\phina-pgo.exe'
}
$pgoDir = Join-Path $env:TEMP 'phina-pgo-profile'
if (Test-Path $pgoDir) { Remove-Item -Recurse -Force $pgoDir }
New-Item -ItemType Directory -Force -Path $pgoDir | Out-Null

$sysroot = (& rustc --print sysroot).Trim()
$hostTriple = (& rustc -vV | Select-String '^host:').ToString().Split(' ')[1].Trim()
$llvmProfdata = Join-Path $sysroot "lib\rustlib\$hostTriple\bin\llvm-profdata.exe"
if (-not (Test-Path $llvmProfdata)) {
    throw "llvm-profdata.exe not found at $llvmProfdata. Run: rustup component add llvm-tools-preview"
}

Push-Location $repoRoot
try {
    Write-Host "[1/4] Building PGO-instrumented binary (-C target-cpu=$TargetCpu)..."
    $env:RUSTFLAGS = "-C target-cpu=$TargetCpu -C profile-generate=$pgoDir"
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[2/4] Collecting profile data via bench depth $ProfileDepth..."
    & ".\target\release\phina.exe" bench $ProfileDepth 1
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[3/4] Merging raw profile data..."
    $mergedProf = Join-Path $pgoDir 'merged.profdata'
    $rawFiles = @(Get-ChildItem -Path $pgoDir -Filter '*.profraw' | ForEach-Object { $_.FullName })
    if ($rawFiles.Count -eq 0) { throw "No .profraw files generated in $pgoDir" }
    & $llvmProfdata merge -o $mergedProf @rawFiles
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[4/4] Building final PGO-optimized binary..."
    $env:RUSTFLAGS = "-C target-cpu=$TargetCpu -C profile-use=$mergedProf"
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $outDir = Split-Path -Parent $OutExe
    if ($outDir) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
    Copy-Item -Force ".\target\release\phina.exe" $OutExe

    Write-Host "Verifying PGO binary NNUE parity and speed..."
    & $OutExe verify-nnue
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & $OutExe bench 10 1
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "PGO build ready: $OutExe"
} finally {
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
