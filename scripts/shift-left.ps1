param(
    [ValidateSet('quick', 'full', 'release')]
    [string]$Stage = 'quick'
)

$ErrorActionPreference = 'Stop'
$repoRoot = Resolve-Path (Join-Path $PSScriptRoot '..')

function Step([string]$Label) {
    Write-Host ""
    Write-Host "=== [SHIFT-LEFT:$Stage] $Label ===" -ForegroundColor Cyan
}

Push-Location $repoRoot
try {
    # --- STAGE 0: QUICK (Pre-Commit) ---
    Step "1. Formatting check (cargo fmt)"
    & cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "cargo fmt failed. Run: cargo fmt --all" }

    Step "2. Zero-dependency Cargo.toml invariant"
    $cargoText = Get-Content ".\Cargo.toml" -Raw
    if ($cargoText -match '(?ms)^\[dependencies\]\s*\r?\n\s*[A-Za-z0-9_-]+\s*=') {
        throw "Cargo.toml [dependencies] must stay empty for zero-dependency Phina builds."
    }
    Write-Host "Zero external crate dependencies verified."

    Step "3. Network manifest & SHA-256 check"
    $manifest = Get-Content ".\networks\manifest.json" -Raw | ConvertFrom-Json
    if (-not $manifest.active_network) { throw "networks/manifest.json missing active_network" }
    $netPath = ".\networks\phina.nnue"
    if (Test-Path $netPath) {
        $actual = (Get-FileHash -Algorithm SHA256 $netPath).Hash.ToLower()
        $expected = (Get-Content ".\networks\default.sha256" -Raw).Trim().Split()[0].ToLower()
        if ($actual -ne $expected) {
            throw "networks/phina.nnue SHA-256 mismatch: got $actual, expected $expected"
        }
        Write-Host "networks/phina.nnue SHA-256 verified ($actual)."
    } else {
        Write-Host "networks/phina.nnue not present locally (skipping binary hash check)."
    }

    Step "4. Contamination, secret & link hygiene scan"
    $envHits = Get-ChildItem -File -Filter ".env*" -ErrorAction SilentlyContinue
    if ($envHits) { throw "Found .env file in repository root!" }
    $trackedFiles = @(git ls-files)
    foreach ($tf in $trackedFiles) {
        if (-not (Test-Path $tf)) { continue }
        if ($tf -eq 'scripts/shift-left.ps1') { continue }
        $rawText = [System.IO.File]::ReadAllText((Resolve-Path $tf))
        if ($rawText -match '[A-Za-z]:\\Users\\') {
            throw "Hardcoded local user path detected in tracked file: $tf"
        }
        if ($tf -match '\.md$' -and $rawText -match '`https?://[^`]+`') {
            throw "Unclickable backticked URL detected in Markdown file: $tf"
        }
    }
    Write-Host "Zero secrets, zero hardcoded user paths, and zero unclickable URLs verified."

    Step "5. Native clippy lint gate (-D warnings)"
    $env:RUSTFLAGS = "-C target-cpu=native"
    & cargo clippy --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "Native clippy failed." }

    if ($Stage -eq 'quick') {
        Write-Host "`n[PASS] Shift-Left QUICK gate succeeded." -ForegroundColor Green
        return
    }

    # --- STAGE 1: FULL (Pre-Merge to dev) ---
    Step "6. AVX-512+VNNI (x86-64-v4) static clippy check"
    $env:RUSTFLAGS = "-C target-cpu=x86-64-v4 -C target-feature=+avx512vnni"
    & cargo clippy --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "AVX-512+VNNI clippy failed." }

    Step "7. Release test suite (Perft, Chess960, NNUE parity, Search rules, UCI)"
    $env:RUSTFLAGS = "-C target-cpu=native"
    & cargo test --release
    if ($LASTEXITCODE -ne 0) { throw "cargo test --release failed." }

    Step "8. Release binary build & bit-exact NNUE verification (0 diffs)"
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed." }
    & ".\target\release\phina.exe" verify-nnue
    if ($LASTEXITCODE -ne 0) { throw "phina verify-nnue failed." }

    Step "9. Single-thread bench determinism check (2 consecutive runs)"
    $b1 = (& ".\target\release\phina.exe" bench 10 1)
    if ($LASTEXITCODE -ne 0) { throw "bench run 1 failed." }
    $b2 = (& ".\target\release\phina.exe" bench 10 1)
    if ($LASTEXITCODE -ne 0) { throw "bench run 2 failed." }
    $n1 = ($b1 -split '\s+')[0]
    $n2 = ($b2 -split '\s+')[0]
    Write-Host "Run 1: $b1"
    Write-Host "Run 2: $b2"
    if ($n1 -ne $n2) { throw "Non-deterministic 1T bench nodes: $n1 vs $n2" }

    if ($Stage -eq 'full') {
        Write-Host "`n[PASS] Shift-Left FULL gate succeeded ($n1 deterministic nodes)." -ForegroundColor Green
        return
    }

    # --- STAGE 2: RELEASE (Pre-Tag on release/vX.Y.Z) ---
    Step "10. LLVM PGO native build + 1T/4T verification"
    $pgoOut = Join-Path $repoRoot "target\release\phina-pgo.exe"
    & powershell -ExecutionPolicy Bypass -File ".\scripts\build-pgo.ps1" -TargetCpu x86-64-v3 -ProfileDepth 10 -OutExe $pgoOut
    if ($LASTEXITCODE -ne 0) { throw "PGO release build failed." }

    Step "11. 4-thread Lazy SMP benchmark on PGO binary"
    & $pgoOut bench 10 4
    if ($LASTEXITCODE -ne 0) { throw "4T PGO bench failed." }

    Write-Host "`n[PASS] Shift-Left RELEASE gate succeeded." -ForegroundColor Green
} finally {
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
