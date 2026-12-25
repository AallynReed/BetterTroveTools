param(
    [Parameter(Mandatory)] [string] $Exe,
    [string] $Out,
    [string] $Stage
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$resolve = { param($p) $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) }
if (-not $Out -and -not $Stage) { throw 'Give -Out for an archive or -Stage for a bare folder.' }

function Copy-App([string] $app) {
    if (Test-Path $app) { Remove-Item -Recurse -Force $app }
    New-Item -ItemType Directory -Force -Path (Join-Path $app 'web/assets') | Out-Null
    Copy-Item -Path $Exe -Destination $app
    if ($Exe -like '*.exe') {
        Copy-Item -Path (Join-Path (Split-Path -Parent (& $resolve $Exe)) 'BetterTroveToolsCapture.exe') -Destination $app
    }
    Copy-Item -Path (Join-Path $repo 'metadata.json'), (Join-Path $repo 'LICENSE'), (Join-Path $repo 'NOTICE') -Destination $app
    Copy-Item -Path (Join-Path $repo 'data') -Destination $app -Recurse
    foreach ($dir in 'data', 'locale', 'images', 'gems') {
        Copy-Item -Path (Join-Path $repo "web/assets/$dir") -Destination (Join-Path $app 'web/assets') -Recurse
    }
}

if ($Stage) {
    Copy-App (& $resolve $Stage)
    return
}

$Out = & $resolve $Out
$stageDir = "$Out.stage"
$name = 'BetterTroveTools-native'
$app = Join-Path $stageDir $name
Copy-App $app
New-Item -ItemType File -Path (Join-Path $app '.portable') | Out-Null

if (Test-Path $Out) { Remove-Item $Out }
if ($Out -like '*.tar.gz') {
    tar -czf $Out -C $stageDir $name
    if ($LASTEXITCODE -ne 0) { throw "tar failed with $LASTEXITCODE" }
} else {
    Compress-Archive -Path $app -DestinationPath $Out
}
Remove-Item -Recurse -Force $stageDir
