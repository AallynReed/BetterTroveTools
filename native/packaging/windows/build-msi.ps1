param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Out,
    [Parameter(Mandatory)] [string] $Wix,
    [string] $Work
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '../../..')).Path
$resolve = { param($p) $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) }
$Exe = & $resolve $Exe
$Out = & $resolve $Out
$Work = if ($Work) { & $resolve $Work } else { "$Out.work" }

# metadata.json's YYYY.MM.XX[b] becomes YY.MM.XX: an MSI major can't exceed 255.
$appVersion = (Get-Content -Raw (Join-Path $repo 'metadata.json') | ConvertFrom-Json).APP_VERSION
if ($appVersion -notmatch '^(\d+)\.(\d+)\.(\d+)[a-z]?$') { throw "Unrecognised APP_VERSION: $appVersion" }
$version = '{0}.{1}.{2}' -f ([int]$Matches[1] % 100), [int]$Matches[2], [int]$Matches[3]

if (Test-Path $Work) { Remove-Item -Recurse -Force $Work }
$stage = Join-Path $Work 'stage'
& (Join-Path $repo 'native/package.ps1') -Exe $Exe -Stage $stage
Remove-Item (Join-Path $stage (Split-Path -Leaf $Exe))

function Invoke-Wix([string] $tool, [string[]] $arguments) {
    & (Join-Path $Wix "$tool.exe") @arguments -nologo
    if ($LASTEXITCODE -ne 0) { throw "$tool failed with $LASTEXITCODE" }
}

$resources = Join-Path $Work 'resources.wxs'
Invoke-Wix heat @('dir', $stage, '-cg', 'Resources', '-dr', 'INSTALLDIR', '-ag', '-srd', '-sreg', '-scom', '-var', 'var.Stage', '-out', $resources)
$defines = @('-arch', 'x64', "-dVersion=$version", "-dExe=$Exe", "-dStage=$stage", "-dIcon=$(Join-Path $repo 'native/assets/icons/icon.ico')")
Invoke-Wix candle ($defines + @('-out', (Join-Path $Work 'main.wixobj'), (Join-Path $here 'main.wxs')))
Invoke-Wix candle ($defines + @('-out', (Join-Path $Work 'resources.wixobj'), $resources))
Invoke-Wix light @('-ext', 'WixUIExtension', '-cultures:en-us', '-spdb', '-out', $Out, (Join-Path $Work 'main.wixobj'), (Join-Path $Work 'resources.wixobj'))
Remove-Item -Recurse -Force $Work
Write-Host "Built $Out ($version)"
