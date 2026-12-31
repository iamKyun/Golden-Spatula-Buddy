#requires -Version 7.0
param([switch]$Test,[switch]$Smoke,[switch]$Package,[switch]$Installer,[switch]$SyncData,[switch]$CheckOnly)
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$work=Join-Path $PSScriptRoot '.work'
. "$PSScriptRoot/tools/fixtures.ps1"
if ($Installer) {$Package=$true}
if ($CheckOnly -and ($Package -or $Smoke)) {throw 'CheckOnly cannot package or launch a desktop build.'}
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
    "--remap-path-prefix=$PSScriptRoot=golden-spatula-buddy"
  ) -join [char]31
}
$common=@('--release','--manifest-path','src-tauri/Cargo.toml','--locked')
function Invoke-BuddyCargo {
  & $cargo @args
  if($LASTEXITCODE -ne 0){throw "cargo exited $LASTEXITCODE"}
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
  & "$PSScriptRoot/tests/fixtures.ps1"
  node tests/coach.cjs
  if($LASTEXITCODE -ne 0){throw 'Coach test failed'}
  Invoke-BuddyCargo test @common
  if ($Test -and (Test-Path .work/test-2560-1.png) -and (Test-Path .work/sync-test/library.json)) {
    Invoke-BuddyCargo test @common bench::offline '--' --ignored --nocapture
  }
  if ($Test -and (Test-Path .work/research/jinchan-tft-assistant/tests/images/board_ingame.png) -and (Test-Path .work/sync-test/library.json)) {
    node tools/game-2k.cjs
    if ($LASTEXITCODE -ne 0) {throw 'Missing test images'}
    & "$PSScriptRoot/tools/task-fixtures.ps1"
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
  $smokeDir=Join-Path $work 'smoke'
  New-Item -ItemType Directory -Path "$smokeDir\data" -Force | Out-Null
  if(Test-Path "$smokeDir\profile\coach.json"){Remove-Item -LiteralPath "$smokeDir\profile\coach.json" -Force}
  Copy-Item -Path .work/sync-test/* -Destination "$smokeDir\data" -Recurse -Force
  Copy-Item -LiteralPath .work/full-sim.png -Destination "$smokeDir\data\fixture.png" -Force
  Copy-Item -LiteralPath .work/test-2560-1.png -Destination "$smokeDir\data\clipboard.png" -Force
  Copy-Item -LiteralPath models -Destination $smokeDir -Recurse -Force
  if (Test-Path .work/models/vision/manifest.json) {
    Copy-Item -LiteralPath .work/models/vision -Destination "$smokeDir/models" -Recurse -Force
  }
  Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\GoldenSpatulaBuddy.exe" -Destination "$smokeDir\GoldenSpatulaBuddyTest.exe" -Force
  $start=Get-Date
  $testApp=Start-Process -FilePath "$smokeDir\GoldenSpatulaBuddyTest.exe" -WorkingDirectory $smokeDir -PassThru
  if(!$testApp.WaitForExit(135000) -or $testApp.ExitCode -ne 0 -or (Get-Item "$smokeDir\smoke.json").LastWriteTime -lt $start){throw 'UI tests did not finish'}
  node tests/verify.cjs
  if($LASTEXITCODE -ne 0){throw 'Integration test failed'}
}
Invoke-BuddyCargo build @common
$dest=Join-Path $PSScriptRoot 'GoldenSpatulaBuddy'
New-Item -Path "$dest\data\img" -ItemType Directory -Force|Out-Null
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\GoldenSpatulaBuddy.exe" -Destination "$dest\GoldenSpatulaBuddy.exe" -Force
if ($SyncData -and !(Test-Path "$dest\data\library.json")) {
  Copy-Item -Path .work/sync-test/* -Destination "$dest\data" -Recurse -Force
}
Copy-Item -LiteralPath '使用说明.md' -Destination $dest -Force
Copy-BuddyBaseModels "$PSScriptRoot/models" "$dest/models"
if ($Package) {& "$PSScriptRoot\tools\package.ps1" -Binary "$env:CARGO_TARGET_DIR\release\GoldenSpatulaBuddy.exe" -Installer:$Installer}
Write-Output "$dest\GoldenSpatulaBuddy.exe"
