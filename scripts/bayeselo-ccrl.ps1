param(
    [Parameter(Mandatory = $true)]
    [string]$PgnPath,
    [string]$TargetEngine = 'Phina-1.0.0',
    [string]$BayesEloExe = $(if ($env:PHINA_BAYESELO) { $env:PHINA_BAYESELO } else { 'bayeselo' })
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path $PgnPath)) { throw "PGN not found at $PgnPath" }

# Official CCRL Blitz (2+1, 1CPU) ratings from https://computerchess.org.uk/ccrl/404/rating_list_all.html
$ccrlAnchors = @{
    'Clover-6.2'      = 3659
    'Velvet-8.1.1'    = 3648
    'Koivisto-9.0'    = 3632
    'Berserk-10'      = 3630
    'Viridithas-12.0' = 3601
    'Stormphrax-4.1'  = 3580
    'Akimbo-1.0.0'    = 3568
    'Willow-4.0'      = 3532
    'Renegade-1.0.0'  = 3457
    'Integral-4'      = 3447
}

# Step 1: Run BayesElo centered at 0 to get raw relative Bayesian ratings
$tmpCmd = Join-Path $env:TEMP 'phina_bayeselo_cmd.txt'
[System.IO.File]::WriteAllText($tmpCmd, "readpgn $PgnPath`nelo`nmm`nexactdist`nratings`nx`nx`n", [System.Text.Encoding]::ASCII)
$rawOut = cmd /c "`"$BayesEloExe`" < `"$tmpCmd`""

$bayesRaw = @{}
foreach ($line in $rawOut) {
    if ($line -match '^\s*\d+\s+(\S+)\s+(-?\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+%)\s+(-?\d+)\s+(\d+%)') {
        $bayesRaw[$matches[1]] = [PSCustomObject]@{
            Name  = $matches[1]
            Elo   = [int]$matches[2]
            Plus  = [int]$matches[3]
            Minus = [int]$matches[4]
            Games = [int]$matches[5]
            Score = $matches[6]
            Draws = $matches[8]
        }
    }
}

# Step 2: Compute exact least-squares offset anchoring the 10 opponents to their official CCRL 2+1 ratings
$diffs = @()
foreach ($k in $ccrlAnchors.Keys) {
    if ($bayesRaw.ContainsKey($k)) {
        $diffs += ($ccrlAnchors[$k] - $bayesRaw[$k].Elo)
    }
}
if ($diffs.Count -eq 0) { throw "No CCRL anchor engines matched in BayesElo output!" }
$anchorOffset = [int][Math]::Round(($diffs | Measure-Object -Average).Average)

# Step 3: Re-run BayesElo with official CCRL offset so the native table is directly on CCRL 2+1 scale
$targetAnchored = $bayesRaw[$TargetEngine].Elo + $anchorOffset
[System.IO.File]::WriteAllText($tmpCmd, "readpgn $PgnPath`nelo`nmm`nexactdist`noffset $targetAnchored $TargetEngine`nratings`nx`nx`n", [System.Text.Encoding]::ASCII)
$finalOut = cmd /c "`"$BayesEloExe`" < `"$tmpCmd`""

Write-Host "=== BAYESIAN ELO (ANCHORED TO OFFICIAL CCRL BLITZ 2+1, $($diffs.Count) ANCHORS) ===" -ForegroundColor Cyan
$finalOut | Select-String -Pattern '^\s*(Rank|\d+)\s+' | ForEach-Object { $_.Line }

Write-Host "`n=== ANCHOR CALIBRATION CHECK ===" -ForegroundColor Cyan
foreach ($k in ($ccrlAnchors.Keys | Sort-Object { -$ccrlAnchors[$_] })) {
    if ($bayesRaw.ContainsKey($k)) {
        $est = $bayesRaw[$k].Elo + $anchorOffset
        $off = $ccrlAnchors[$k]
        Write-Host ("{0,-16} | Official CCRL 2+1: {1,4} | BayesElo Fit: {2,4} (delta {3:+0;-0;0})" -f $k, $off, $est, ($est - $off))
    }
}
$t = $bayesRaw[$TargetEngine]
Write-Host ("`n>>> {0} CALIBRATED CCRL 2+1 BAYESIAN ELO: {1} (+{2} / -{3}) over {4} games (Score {5}, Draws {6}) <<<" -f $TargetEngine, $targetAnchored, $t.Plus, $t.Minus, $t.Games, $t.Score, $t.Draws) -ForegroundColor Green
