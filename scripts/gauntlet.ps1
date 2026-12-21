param(
    [string]$Candidate = '',
    [string]$CandidateName = 'Phina-1.0.0',
    [Parameter(Mandatory = $true)]
    [string]$EnginesDir,
    [string]$Fastchess = $(if ($env:PHINA_FASTCHESS) { $env:PHINA_FASTCHESS } else { 'fastchess' }),
    [string]$Book = $(if ($env:PHINA_BOOK) { $env:PHINA_BOOK } else { '8moves_v3.epd' }),
    [string]$OutDir = '',
    [string]$Tc = '8+0.08',
    [int]$Hash = 64,
    [int]$Threads = 1,
    [int]$Concurrency = 8,
    [int]$RoundsPerOpponent = 250,
    [string]$PgnName = 'phina_v1_ccrl_5000g_8p08.pgn',
    [switch]$NoAdjudicate
)

$ErrorActionPreference = 'Stop'

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot '..')
if (-not $Candidate) { $Candidate = Join-Path $repoRoot 'target\release\phina.exe' }
if (-not $OutDir) { $OutDir = Join-Path $repoRoot 'target\matches' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$pgnOut = Join-Path $OutDir $PgnName

if (-not (Test-Path $Candidate)) { throw "Candidate binary not found at $Candidate" }
if (-not (Test-Path $Book)) { throw "Opening book not found at $Book (set -Book or PHINA_BOOK)" }

$opponents = @(
    @{ Name = 'Clover-6.2';      Exe = Join-Path $EnginesDir 'Clover-6.2\Clover.6.2-avx2.exe' },
    @{ Name = 'Velvet-8.1.1';    Exe = Join-Path $EnginesDir 'Velvet-8.1.1\velvet-v8.1.1-x86_64-avx2.exe' },
    @{ Name = 'Koivisto-9.0';    Exe = Join-Path $EnginesDir 'Koivisto-9.0\Koivisto_9.0-windows-avx2-pgo.exe' },
    @{ Name = 'Berserk-10';      Exe = Join-Path $EnginesDir 'Berserk-10\berserk-10-x64-avx2-pext.exe' },
    @{ Name = 'Viridithas-12.0'; Exe = Join-Path $EnginesDir 'Viridithas-12.0\viridithas-12.0.0-x86_64-win-v3.exe' },
    @{ Name = 'Stormphrax-4.1';  Exe = Join-Path $EnginesDir 'Stormphrax-4.1\stormphrax-4.1.0-avx2-bmi2.exe' },
    @{ Name = 'Akimbo-1.0.0';    Exe = Join-Path $EnginesDir 'Akimbo-1.0.0\akimbo-1.0.0-avx2.exe' },
    @{ Name = 'Willow-4.0';      Exe = Join-Path $EnginesDir 'Willow-4.0\willow-v3-windows.exe' },
    @{ Name = 'Renegade-1.0.0';  Exe = Join-Path $EnginesDir 'Renegade-1.0.0\Renegade_1.0.0_windows_x86-64-bmi2.exe' },
    @{ Name = 'Integral-4';      Exe = Join-Path $EnginesDir 'Integral-4\integral_x86_64_bmi2.exe' }
)

$argsList = @(
    '-tournament', 'gauntlet',
    '-engine', "cmd=$Candidate", "name=$CandidateName", "option.Hash=$Hash", "option.Threads=$Threads"
)

foreach ($op in $opponents) {
    if (-not (Test-Path $op.Exe)) {
        throw "Missing gauntlet opponent $($op.Name) at $($op.Exe)"
    }
    $argsList += @('-engine', "cmd=$($op.Exe)", "name=$($op.Name)", "option.Hash=$Hash", "option.Threads=$Threads")
}

$argsList += @(
    '-each', "tc=$Tc",
    '-rounds', "$RoundsPerOpponent",
    '-games', '2',
    '-repeat',
    '-concurrency', "$Concurrency",
    '-openings', "file=$Book", 'format=epd', 'order=random',
    '-autosaveinterval', '20',
    '-pgnout', "file=$pgnOut",
    '-recover'
)

if (-not $NoAdjudicate) {
    $argsList += @(
        '-resign', 'movecount=5', 'score=1500', 'twosided=true',
        '-draw', 'movenumber=40', 'movecount=8', 'score=15'
    )
}

Push-Location $OutDir
try {
    Write-Host "Running 10-engine CCRL gauntlet: $CandidateName ($($RoundsPerOpponent * 2) games/opponent, $($RoundsPerOpponent * 20) total, tc=$Tc, c=$Concurrency)..."
    & $Fastchess @argsList
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
