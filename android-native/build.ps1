# Builds btt-core for Android, then the debug APK, or with -Release the release APK and AAB.
# Everything generated goes under -Out.
param([Parameter(Mandatory)] [string] $Out, [switch] $Release)
$ErrorActionPreference = 'Stop'

$ndkVersion = '29.0.14206865'
$abis = [ordered]@{ 'aarch64-linux-android' = 'arm64-v8a'; 'armv7-linux-androideabi' = 'armeabi-v7a'; 'x86_64-linux-android' = 'x86_64' }

if (-not $env:ANDROID_HOME) { throw 'ANDROID_HOME is not set.' }
if (-not $env:JAVA_HOME) { throw 'JAVA_HOME is not set. Android Studio ships one in its jbr folder.' }
$ndkHost, $cmd, $exe, $gradlew = if ($IsLinux) { 'linux-x86_64', '', '', 'gradlew' } else { 'windows-x86_64', '.cmd', '.exe', 'gradlew.bat' }
$bin = Join-Path $env:ANDROID_HOME "ndk/$ndkVersion/toolchains/llvm/prebuilt/$ndkHost/bin"
if (-not (Test-Path $bin)) { throw "NDK $ndkVersion is not installed at $bin." }

$repo = Split-Path -Parent $PSScriptRoot
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$env:CARGO_TARGET_DIR = Join-Path $Out 'target'
$jniLibs = Join-Path $Out 'jniLibs'

$targets = @()
foreach ($triple in $abis.Keys) {
    $id = $triple.Replace('-', '_')
    $clang = Join-Path $bin "$($triple.Replace('armv7-', 'armv7a-'))26-clang$cmd"
    Set-Item "env:CC_$id" $clang
    Set-Item "env:AR_$id" (Join-Path $bin "llvm-ar$exe")
    Set-Item "env:CARGO_TARGET_$($id.ToUpper())_LINKER" $clang
    $targets += '--target', $triple
}
cargo build --release --manifest-path (Join-Path $repo 'Cargo.toml') -p btt-android @targets
if ($LASTEXITCODE -ne 0) { throw "cargo failed with $LASTEXITCODE" }

foreach ($triple in $abis.Keys) {
    $dir = Join-Path $jniLibs $abis[$triple]
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item (Join-Path $env:CARGO_TARGET_DIR "$triple/release/libbtt_android.so") $dir
}

$gradleOut = Join-Path $Out 'gradle'
$tasks = @(if ($Release) { ':app:assembleRelease', ':app:bundleRelease' } else { ':app:assembleDebug' })
& (Join-Path $PSScriptRoot $gradlew) -p $PSScriptRoot --no-daemon --project-cache-dir (Join-Path $Out 'gradle-cache') "-PbttBuildDir=$gradleOut" "-PbttJniLibs=$jniLibs" @tasks
if ($LASTEXITCODE -ne 0) { throw "gradle failed with $LASTEXITCODE" }
Get-ChildItem (Join-Path $gradleOut 'outputs') -Recurse -Include *.apk, *.aab
