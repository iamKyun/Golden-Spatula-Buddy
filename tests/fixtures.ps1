#requires -Version 7.0
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
. "$root/tools/fixtures.ps1"
$work=Join-Path $root '.work'
$case=New-BuddyTestDirectory $work
function Add-BuddySample([string]$Name,[string]$Content='sample') {
  $path=Join-Path $case $Name
  New-Item -ItemType Directory -Force -Path (Split-Path -Parent $path) | Out-Null
  Set-Content -LiteralPath $path -Value $Content -NoNewline
}
function Assert-BuddySample([string]$Folder,[string]$Name,[bool]$Expected) {
  if ((Test-Path -LiteralPath "$Folder/$Name" -PathType Leaf) -ne $Expected) {
    throw "Unexpected desktop fixture $Name (expected presence $Expected)"
  }
}
try {
  Add-BuddySample 'sync-test/library.json' '{"set":19,"version":"19.2d"}'
  foreach ($file in @('test-2560-1.png','full-sim.png','sync-test/knowledge.sqlite3','sync-test/img/19-h1551.png',
    'sync-test/img/18-h1551.png','sync-test/img/extra.png','sync-test/profile/coach.json','sync-test/official.json',
    'smoke/profile/coach.json','smoke/smoke.json','smoke/data/lineup-2k.png','smoke/models/identity/identity.json',
    'models/vision/manifest.json','models/augments/augments.json','models/identity/identity.onnx')) {
    Add-BuddySample $file
  }
  $bare=New-BuddyTestDirectory $case
  Initialize-BuddySmoke $case $bare
  foreach ($file in 'data/library.json','data/knowledge.sqlite3','data/img/19-h1551.png','data/fixture.png','data/clipboard.png','models/mobilenet.onnx') {
    Assert-BuddySample $bare $file $true
  }
  foreach ($file in 'data/official.json','data/lineup-2k.png','data/img/18-h1551.png','data/img/extra.png',
    'data/profile/coach.json','profile/coach.json','smoke.json','models/vision/manifest.json',
    'models/augments/augments.json','models/identity/identity.json','models/identity/identity.onnx') {
    Assert-BuddySample $bare $file $false
  }
  $vision="$bare/models/builtin"
  $bundle=Get-BuddyBuiltinFiles $vision
  if ($bundle.Count -ne 18 -or $bundle.Count -ne (Get-ChildItem -LiteralPath $vision -File).Count) {
    throw 'Desktop fixture is missing the application models'
  }
  Set-Content -LiteralPath "$vision/identity.onnx" -Value 'damaged'
  $refused=$false
  try { Get-BuddyBuiltinFiles $vision } catch { $refused=$_.Exception.Message -like '*digest*' }
  if (!$refused) {throw 'A corrupted identity classifier was accepted'}
  $refused=$false
  try { Initialize-BuddySmoke $case $bare } catch { $refused=$_.Exception.Message -like '*empty directory*' }
  if (!$refused) {throw 'Reusing a desktop test directory should fail'}
  foreach ($file in 'lineup-2k.png','ml/qq19/official.json','models/augments/augments.onnx','models/identity/identity.json',
    'models/vision/names.json','models/vision/names.onnx','models/vision/board.onnx','models/vision/rec.onnx',
    'models/vision/onnxruntime.dll','models/vision/extra.onnx') {
    Add-BuddySample $file
  }
  $full=New-BuddyTestDirectory $case
  Initialize-BuddySmoke $case $full
  foreach ($file in 'data/lineup-2k.png','data/official.json','models/augments/augments.json','models/augments/augments.onnx',
    'models/identity/identity.json','models/identity/identity.onnx','models/vision/manifest.json','models/vision/onnxruntime.dll') {
    Assert-BuddySample $full $file $true
  }
  Assert-BuddySample $full 'models/vision/extra.onnx' $false
  Assert-BuddySample $case 'smoke/profile/coach.json' $true
  # A brief file lock must not fail the entire build after the WebView exits.
  $busy=New-BuddyTestDirectory $case
  $handle=[IO.File]::Open("$busy/test.exe",'Create','Write','None')
  try {
    $release=Start-ThreadJob -ArgumentList $handle -ScriptBlock {
      param($file)
      Start-Sleep -Milliseconds 200
      $file.Dispose()
    }
    Remove-BuddyTestDirectory $case $busy
    if (Test-Path -LiteralPath $busy) {throw 'Temporary desktop test directory still exists'}
    Receive-Job -Job $release -Wait -AutoRemoveJob -ErrorAction Stop
  } finally {
    $handle.Dispose()
  }
  $refused=$false
  try { Remove-BuddyTestDirectory $case "$case/smoke" } catch { $refused=$_.Exception.Message -like 'Refusing to remove*' }
  if (!$refused) {throw 'Cleanup allowed a directory outside the temporary desktop test area'}
  Assert-BuddySample $case 'smoke/profile/coach.json' $true
  Write-Output 'PASS • fresh desktop fixtures, same-season icons, optional packs and private profile isolation'
} finally {
  Remove-BuddyTestDirectory $work $case
}
