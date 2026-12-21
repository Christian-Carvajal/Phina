param(
    [Parameter(Mandatory = $true)]
    [string]$Name,
    [ValidateSet('sprt', 'match')]
    [string]$Mode = 'sprt',
    [string]$Candidate = '',
    [Parameter(Mandatory = $true)]
    [string]$Baseline,
    [string]$BaselineName = 'Phina-base',
    [string]$Fastchess = $(if ($env:PHINA_FASTCHESS) { $env:PHINA_FASTCHESS } else { 'fastchess' }),
    [string]$Book = $(if ($env:PHINA_BOOK) { $env:PHINA_BOOK } else { '8moves_v3.epd' }),
    [string]$OutDir = '',
    [string]$Tc = '8+0.08',
    [int]$Hash = 64,
    [int]$Threads = 1,
    [int]$Concurrency = 8,
    [int]$Rounds = 50,
    [double]$Elo0 = 0.0,
    [double]$Elo1 = 10.0
)

$ErrorActionPreference = 'Stop'

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot '..')
if (-not $Candidate) { $Candidate = Join-Path $repoRoot 'target\release\phina.exe' }
if (-not $OutDir) { $OutDir = Join-Path $repoRoot 'target\matches' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$pgn = Join-Path $OutDir "$Name.pgn"

if (-not (Test-Path $Candidate)) { throw "Candidate binary not found at $Candidate" }
if (-not (Test-Path $Baseline)) { throw "Baseline binary not found at $Baseline" }
if (-not (Test-Path $Book)) { throw "Opening book not found at $Book (set -Book or PHINA_BOOK)" }

$argsList = @(
    '-engine', "cmd=$Candidate", "name=$Name", "option.Hash=$Hash", "option.Threads=$Threads",
    '-engine', "cmd=$Baseline", "name=$BaselineName", "option.Hash=$Hash", "option.Threads=$Threads",
    '-each', "tc=$Tc",
    '-concurrency', "$Concurrency",
    '-openings', "file=$Book", 'format=epd', 'order=random',
    '-resign', 'movecount=5', 'score=1500', 'twosided=true',
    '-draw', 'movenumber=40', 'movecount=8', 'score=15',
    '-pgnout', "file=$pgn",
    '-recover'
)

if ($Mode -eq 'sprt') {
    $argsList += @('-rounds', '250', '-repeat', '-sprt', "elo0=$Elo0", "elo1=$Elo1", 'alpha=0.05', 'beta=0.05')
} else {
    $argsList += @('-rounds', "$Rounds", '-repeat')
}

Push-Location $OutDir
try {
    & $Fastchess @argsList
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
