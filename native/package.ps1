param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$stage = "$Out.stage"
$name = 'BetterTroveTools-native'
$app = Join-Path $stage $name
New-Item -ItemType Directory -Force -Path (Join-Path $app 'web/assets') | Out-Null

Copy-Item -Path $Exe -Destination $app
Copy-Item -Path (Join-Path $repo 'metadata.json'), (Join-Path $repo 'LICENSE') -Destination $app
Copy-Item -Path (Join-Path $repo 'data') -Destination $app -Recurse
foreach ($dir in 'data', 'locale', 'images') {
    Copy-Item -Path (Join-Path $repo "web/assets/$dir") -Destination (Join-Path $app 'web/assets') -Recurse
}

if (Test-Path $Out) { Remove-Item $Out }
if ($Out -like '*.tar.gz') {
    tar -czf $Out -C $stage $name
    if ($LASTEXITCODE -ne 0) { throw "tar failed with $LASTEXITCODE" }
} else {
    Compress-Archive -Path $app -DestinationPath $Out
}
Remove-Item -Recurse -Force $stage
