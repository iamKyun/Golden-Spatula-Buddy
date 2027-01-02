#requires -Version 7.0
param(
  [switch]$Test,[switch]$Smoke,[switch]$Package,[switch]$Installer,[switch]$SyncData,[switch]$CheckOnly,
  [ValidateSet('alpha','beta','release','stable')][string]$Channel='beta'
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$work=Join-Path $root '.work'
. "$PSScriptRoot/fixtures.ps1"
$Channel=$Channel.ToLowerInvariant()
if ($Channel -eq 'release') {$Channel='stable'}
if ($Installer) {$Package=$true}
if ($CheckOnly -and ($Package -or $Smoke)) {throw 'CheckOnly cannot package or launch a desktop build.'}
if ($Channel -eq 'alpha' -and $Package) {throw 'Alpha is for development only. Use beta for test packages.'}
if ($Channel -eq 'stable' -and !$Package) {throw 'Use -Channel release only with -Package or -Installer.'}
# Checks and smoke tests always run as beta. Only the final binary uses the requested channel.
$buildChannel='beta'
if (Test-Path -LiteralPath "$work\cargo\bin\cargo.exe") {
  $env:RUSTUP_HOME=Join-Path $work 'rustup'
  $env:CARGO_HOME=Join-Path $work 'cargo'
  $env:PATH="$env:CARGO_HOME\bin;$env:PATH"
}
if (!$env:CARGO_TARGET_DIR) {$env:CARGO_TARGET_DIR=Join-Path $work 'target'}
$env:TEMP=Join-Path $work 'temp'
$env:TMP=$env:TEMP
$env:TMPDIR=$env:TEMP
if (!$env:CARGO_BUILD_JOBS) {$env:CARGO_BUILD_JOBS='8'}
$env:CARGO_HTTP_MULTIPLEXING='false'
$env:CARGO_PROFILE_RELEASE_OPT_LEVEL='2'
New-Item -ItemType Directory -Path $env:TEMP -Force | Out-Null
$cargo=(Get-Command cargo.exe -CommandType Application -ErrorAction Stop).Source
if ($Package -and !$env:RUSTFLAGS -and !$env:CARGO_ENCODED_RUSTFLAGS) {
  $cargoHome=if ($env:CARGO_HOME) {$env:CARGO_HOME} else {Join-Path $HOME '.cargo'}
  $env:CARGO_ENCODED_RUSTFLAGS=@(
    "--remap-path-prefix=$cargoHome\registry=registry"
    "--remap-path-prefix=$root=golden-spatula-buddy"
  ) -join [char]31
}
$common=@('--release','--manifest-path','src-tauri/Cargo.toml','--locked')
function Invoke-BuddyCargo {
  $previous=$env:BUDDY_BUILD_CHANNEL
  try {
    $env:BUDDY_BUILD_CHANNEL=$buildChannel
    & $cargo @args
    if($LASTEXITCODE -ne 0){throw "cargo exited $LASTEXITCODE"}
  } finally {$env:BUDDY_BUILD_CHANNEL=$previous}
}
if ($SyncData) {
  Invoke-BuddyCargo test @common data::tests::online '--' --ignored --nocapture
  Invoke-BuddyCargo test @common knowledge::generate '--' --ignored --nocapture
}
if ($Test -or $CheckOnly) {
  foreach ($file in Get-ChildItem ui/*.js,src-tauri/checks/*.js,tools/*.cjs,tests/*.cjs -File) {
    node --check $file.FullName
    if ($LASTEXITCODE -ne 0) {throw "JavaScript syntax check failed: $($file.Name)"}
  }
  & "$root/tests/fixtures.ps1"
  node tests/repository.cjs
  if($LASTEXITCODE -ne 0){throw 'Repository check failed'}
  node tests/coach.cjs
  if($LASTEXITCODE -ne 0){throw 'Coach test failed'}
  Invoke-BuddyCargo test @common
  if ($Test -and (Test-Path .work/test-2560-1.png) -and (Test-Path .work/sync-test/library.json)) {
    Invoke-BuddyCargo test @common bench::offline '--' --ignored --nocapture
  }
  if ($Test -and (Test-Path .work/research/jinchan-tft-assistant/tests/images/board_ingame.png) -and (Test-Path .work/sync-test/library.json)) {
    node tools/game-2k.cjs
    if ($LASTEXITCODE -ne 0) {throw 'Missing test images'}
    & "$PSScriptRoot/task-fixtures.ps1"
    Invoke-BuddyCargo test @common bench::more '--' --ignored --nocapture
    if ((Test-Path .work/models/vision/manifest.json) -and (Test-Path .work/ml/board/split.json)) {
      Invoke-BuddyCargo test @common local_models_2k '--' --ignored --nocapture
    }
  }
}
if ($CheckOnly) {return}
if ($Smoke) {
  foreach ($path in '.work/sync-test/library.json','.work/test-2560-1.png','.work/full-sim.png','.work/rust-1280-0.json') {
    if (!(Test-Path -LiteralPath $path)) {throw "Missing desktop fixture $path. See docs/DEVELOPMENT.md."}
  }
  if (Get-Process -Name GoldenSpatulaBuddy,GoldenSpatulaBuddyTest,JccHelper -ErrorAction SilentlyContinue) {throw 'Close Golden Spatula Buddy before running the desktop test.'}
  Invoke-BuddyCargo build @common --features smoke
  # Verify only artifacts produced by this run. An old WebView, captured image
  # or optional model must never turn a missing input into a passing test.
  $smokeDir=New-BuddyTestDirectory $work
  try {
    Initialize-BuddySmoke $work $smokeDir
    $exe=Join-Path $smokeDir 'GoldenSpatulaBuddyTest.exe'
    Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\GoldenSpatulaBuddy.exe" -Destination $exe
    $testApp=Start-Process -FilePath $exe -WorkingDirectory $smokeDir -WindowStyle Hidden -PassThru
    if(!$testApp.WaitForExit(135000) -or $testApp.ExitCode -ne 0 -or !(Test-Path -LiteralPath "$smokeDir/smoke.json")) {
      throw 'UI tests did not finish'
    }
    node tests/verify.cjs $smokeDir
    if($LASTEXITCODE -ne 0){throw 'Integration test failed'}
    $results=New-Item -ItemType Directory -Force -Path "$work/smoke"
    Get-ChildItem -LiteralPath $smokeDir -Filter '*.png' -File | Copy-Item -Destination $results.FullName -Force
    Copy-Item -LiteralPath "$smokeDir/diagnostic-sample.json","$smokeDir/smoke.json" -Destination $results.FullName -Force
  } catch {
    Write-Warning "Desktop test failed. Inspect this run in $smokeDir"
    throw
  }
  Remove-BuddyTestDirectory $work $smokeDir
}
$buildChannel=$Channel
Invoke-BuddyCargo build @common
$binary=Join-Path $env:CARGO_TARGET_DIR 'release/GoldenSpatulaBuddy.exe'
if ($Package) {
  & "$PSScriptRoot/package.ps1" -Binary $binary -Installer:$Installer -Channel $Channel
  if ($Channel -eq 'stable') {return}
}
$dest=Join-Path $root 'GoldenSpatulaBuddy'
New-Item -Path "$dest\data\img" -ItemType Directory -Force|Out-Null
Copy-Item -LiteralPath $binary -Destination "$dest\GoldenSpatulaBuddy.exe" -Force
if ($SyncData -and !(Test-Path "$dest\data\library.json")) {
  Copy-BuddyLibrary "$work/datatft-test" "$dest/data"
}
Copy-BuddyBaseModels "$root/models" "$dest/models"
Copy-BuddyBuiltinModels "$root/models/builtin" "$dest/models/builtin"
Write-Output "$dest\GoldenSpatulaBuddy.exe"
