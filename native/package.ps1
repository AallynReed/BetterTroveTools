param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$stage = "$Out.stage"
$app = Join-Path $stage 'BetterTroveTools-native'
New-Item -ItemType Directory -Force -Path (Join-Path $app 'web\assets') | Out-Null

Copy-Item -Path $Exe -Destination (Join-Path $app 'btt-native.exe')
Copy-Item -Path (Join-Path $repo 'metadata.json'), (Join-Path $repo 'LICENSE') -Destination $app
Copy-Item -Path (Join-Path $repo 'data') -Destination $app -Recurse
foreach ($dir in 'data', 'locale', 'images') {
    Copy-Item -Path (Join-Path $repo "web\assets\$dir") -Destination (Join-Path $app 'web\assets') -Recurse
}

if (Test-Path $Out) { Remove-Item $Out }
Compress-Archive -Path $app -DestinationPath $Out
Remove-Item -Recurse -Force $stage
