#requires -Version 7.0
# Explicit integration test on an account without a pre-existing installed copy.
param([ValidateSet('alpha','beta')][string]$Channel='beta')
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
. "$root/tools/fixtures.ps1"
$work=Join-Path $root '.work'
$baseVersion=(Get-Content -LiteralPath "$root/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
$version=$baseVersion+'-'+$Channel.ToLowerInvariant()
$base="$root/dist/GoldenSpatulaBuddy-v$version-Windows-x64"
$setup="$base-Setup.exe"
$entry='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GoldenSpatulaBuddy'
$start=Join-Path ([Environment]::GetFolderPath('Programs')) '金铲铲搭子.lnk'
$desktop=Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) '金铲铲搭子.lnk'
if (Get-Process -Name GoldenSpatulaBuddy -ErrorAction SilentlyContinue) {throw 'Close the running application before testing.'}
foreach ($item in $entry,$start,$desktop) {
  if (Test-Path -LiteralPath $item) {throw 'Use a clean Windows account for the installer test. An existing installation or shortcut was found.'}
}
foreach ($file in $setup,"$base.zip") {
  $expected=((Get-Content -LiteralPath "$file.sha256" -Raw) -split ' ')[0]
  if ((Get-FileHash -LiteralPath $file).Hash -ne $expected) {throw 'Package checksum mismatch'}
}
function Invoke-BuddySetup([string]$Path,[string]$Arguments,[int]$Expected=0) {
  $p=Start-Process -FilePath $Path -ArgumentList $Arguments -WindowStyle Hidden -PassThru
  if (!$p.WaitForExit(90000) -or $p.ExitCode -ne $Expected) {
    throw "Installer exit code $($p.ExitCode), expected $Expected"
  }
}
function Assert-BuddyData([string]$Stage) {
  foreach ($name in $sentinels.Keys) {
    $file=Join-Path $install $name
    if (!(Test-Path -LiteralPath $file -PathType Leaf) -or
        (Get-FileHash -LiteralPath $file).Hash -ne $sentinels[$name]) {
      throw "Modified user data after $Stage - $name"
    }
  }
}
function Assert-BuddyRemoved {
  # A normal NSIS uninstaller copies itself to TEMP and returns before that child.
  $until=[DateTime]::UtcNow.AddSeconds(30)
  do {
    if (!(Test-Path -LiteralPath $entry) -and !(Test-Path -LiteralPath $uninstall) -and
        (!(Test-Path -LiteralPath $install) -or
         ((Get-Content -LiteralPath "$install/.GoldenSpatulaBuddy.ini" -Raw -ErrorAction SilentlyContinue) -match 'State=preserved'))) {
      return
    }
    Start-Sleep -Milliseconds 100
  } while ([DateTime]::UtcNow -lt $until)
  throw 'Uninstall did not finish'
}
function Assert-BuddyVersionRejected([string]$Sentinel) {
  # Change only the registration we just created under the checked test path.
  $registration=Get-ItemProperty -LiteralPath $entry
  if ($registration.InstallLocation -ne $install -or $registration.DisplayVersion -ne $version -or
      $registration.UninstallString -ne ('"'+$uninstall+'"')) {throw 'Not our test registration'}
  $before=(Get-Item -LiteralPath $exe).LastWriteTimeUtc
  Set-ItemProperty -LiteralPath $entry -Name DisplayVersion -Value $Sentinel
  try {
    Invoke-BuddySetup $setup "/S /D=$install" 9
    $after=Get-ItemProperty -LiteralPath $entry
    if ($after.InstallLocation -ne $install -or $after.DisplayVersion -ne $Sentinel -or
        (Get-Item -LiteralPath $exe).LastWriteTimeUtc -ne $before) {throw 'Rejected setup changed the installation'}
  } finally {
    $after=Get-ItemProperty -LiteralPath $entry
    if ($after.InstallLocation -eq $install -and $after.DisplayVersion -eq $Sentinel -and
        $after.UninstallString -eq ('"'+$uninstall+'"')) {
      Set-ItemProperty -LiteralPath $entry -Name DisplayVersion -Value $version
    }
  }
}
$case=New-BuddyTestDirectory $work
$install=Join-Path $case '安装 目录'
$exe=Join-Path $install 'GoldenSpatulaBuddy.exe'
$uninstall=Join-Path $install 'Uninstall-GoldenSpatulaBuddy.exe'
$done=$false
try {
  $other=New-Item -ItemType Directory -Path "$case/无关目录"
  Set-Content -LiteralPath "$other/LICENSE" -Value 'unrelated' -NoNewline
  (Get-Item -LiteralPath "$other/LICENSE").Attributes='Hidden'
  Invoke-BuddySetup $setup "/S /D=$other" 5
  (Get-Item -LiteralPath "$other/LICENSE" -Force).Attributes='Normal'
  Set-Content -LiteralPath "$other/GoldenSpatulaBuddy.exe" -Value 'unrelated' -NoNewline
  Invoke-BuddySetup $setup "/S /D=$other" 5
  if ((Get-Content -LiteralPath "$other/LICENSE" -Raw) -ne 'unrelated' -or
      (Get-Content -LiteralPath "$other/GoldenSpatulaBuddy.exe" -Raw) -ne 'unrelated') {throw 'Touched unrelated files'}
  Expand-Archive -LiteralPath "$base.zip" -DestinationPath "$case/portable"
  $linkDir=New-Item -ItemType Junction -Path "$case/链接" -Target "$case/portable"
  try { Invoke-BuddySetup $setup "/S /D=$($linkDir.FullName)" 5 }
  finally { Remove-Item -LiteralPath $linkDir.FullName }
  Invoke-BuddySetup $setup "/S /D=$case\portable" 8
  if ((Test-Path -LiteralPath "$case/portable/.GoldenSpatulaBuddy.ini") -or
      (Test-Path -LiteralPath $entry) -or (Test-Path -LiteralPath $start)) {throw 'Unexpected portable conversion'}
  New-Item -ItemType Directory -Path $install | Out-Null
  Invoke-BuddySetup $setup "/S /D=$install"
  $info=Get-ItemProperty -LiteralPath $entry
  if ($info.InstallLocation -ne $install -or $info.DisplayVersion -ne $version -or
      $info.DisplayName -ne '金铲铲搭子' -or $info.DisplayIcon -ne ('"'+$exe+'",0') -or
      $info.UninstallString -ne ('"'+$uninstall+'"') -or $info.StartShortcut -ne 1 -or
      $info.QuietUninstallString -ne ('"'+$uninstall+'" /S')) {throw 'Invalid Windows uninstall registration'}
  if (!(Test-Path -LiteralPath $start) -or (Test-Path -LiteralPath $desktop)) {throw 'Unexpected shortcut setup'}
  if ((New-Object -ComObject WScript.Shell).CreateShortcut($start).TargetPath -ne $exe) {throw 'Broken shortcut'}
  if (!(Test-Path -LiteralPath "$install/NSIS-LICENSE.txt" -PathType Leaf)) {throw 'Missing NSIS notice'}
  $stamp=[IO.File]::ReadAllBytes("$install/.GoldenSpatulaBuddy.ini")
  if ([Text.Encoding]::ASCII.GetString($stamp) -cne ("[cc.yike.jcchelper]"+[Environment]::NewLine+"State=installed"+[Environment]::NewLine)) {
    throw 'Unexpected installation marker or encoding'
  }
  foreach ($file in Get-ChildItem -LiteralPath "$case/portable" -Recurse -File) {
    $relative=[IO.Path]::GetRelativePath("$case/portable",$file.FullName)
    $actual=Get-FileHash -LiteralPath (Join-Path $install $relative)
    if ($actual.Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {throw "Mismatch: $relative"}
  }
  $sentinels=@{}
  foreach ($name in 'profile/coach.json','profile/rosters.json','profile/roster-import.json','profile/roster-imports.json',
      'webview/sample.txt','data/library.json','models/augments/custom.txt','models/vision-auto/active.json',
      'models/vision/manifest.json','models/identity/identity.json','notes.txt') {
    $file=Join-Path $install $name
    if (Test-Path -LiteralPath $file) {throw "Unexpected bundled user data: $name"}
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $file) | Out-Null
    $content=if ($name -eq 'profile/rosters.json') {
      # Include an intentionally empty season and the marker for a deleted team.
      '{"schema":1,"seasons":{"18":{"records":[],"imported":["mine-removed"]},"19":{"records":[{"id":"mine-test","set":19,"title":"合成阵容","units":[["1","测试甲"]],"notes":{},"stages":{},"tasks":{},"changed":[]}],"imported":[]}}}'
    } else {'test-only'}
    Set-Content -LiteralPath $file -Value $content -Encoding utf8 -NoNewline
    $sentinels[$name]=(Get-FileHash -LiteralPath $file).Hash
  }
  $v=[version]$baseVersion
  Assert-BuddyVersionRejected $baseVersion
  Assert-BuddyVersionRejected "$($v.Major).$($v.Minor).$($v.Build+10)"
  Assert-BuddyVersionRejected "$($v.Major).$($v.Minor+10).0"
  Assert-BuddyVersionRejected "$($v.Major+10).0.0"
  Assert-BuddyVersionRejected '1.0.0-unknown'
  Assert-BuddyVersionRejected '1..0'
  $handle=[IO.File]::Open($exe,'Open','Read','Read')
  try {
    Invoke-BuddySetup $setup "/S /D=$install" 3
    Invoke-BuddySetup $uninstall "/S _?=$install" 3
  } finally { $handle.Dispose() }
  $handle=[IO.File]::Open("$install/models/mobilenet.onnx",'Open','Read','Read')
  try { Invoke-BuddySetup $setup "/S /D=$install" 3 } finally { $handle.Dispose() }
  Invoke-BuddySetup $setup "/S /D=$case\elsewhere" 4
  Invoke-BuddySetup $uninstall "/S _?=$case\portable" 6
  if ((Test-Path -LiteralPath "$case/elsewhere") -or !(Test-Path -LiteralPath "$case/portable/GoldenSpatulaBuddy.exe")) {throw 'Wrong target accepted'}
  Assert-BuddyData 'rejected operations'
  # Model a previous registration, then repair the upgraded installation.
  Set-ItemProperty -LiteralPath $entry -Name DisplayVersion -Value '1.0.0'
  Invoke-BuddySetup $setup "/S /D=$install"
  if ((Get-ItemProperty -LiteralPath $entry).DisplayVersion -ne $version) {throw 'Upgrade did not refresh the version'}
  Assert-BuddyData 'in-place update'
  Invoke-BuddySetup $setup '/S'
  Assert-BuddyData 'same-version repair'
  if ((Get-ItemProperty -LiteralPath $entry).InstallLocation -ne $install) {throw 'Lost custom installation path'}
  if (!(Test-Path -LiteralPath $exe) -or !(Test-Path -LiteralPath $uninstall)) {throw 'Upgrade failed'}
  Invoke-BuddySetup $uninstall "/S"
  Assert-BuddyRemoved
  foreach ($removed in $entry,$start,$exe,$uninstall,"$install/models/mobilenet.onnx","$install/models/builtin","$install/LICENSE") {
    if (Test-Path -LiteralPath $removed) {throw "Leftover installed component: $removed"}
  }
  Assert-BuddyData 'uninstall'
  Set-Content -LiteralPath "$install/LICENSE" -Value 'new user file' -NoNewline
  Invoke-BuddySetup $setup "/S /D=$install" 5
  if ((Get-Content -LiteralPath "$install/LICENSE" -Raw) -ne 'new user file') {throw 'Overwrote new user file'}
  Remove-Item -LiteralPath "$install/LICENSE"
  Invoke-BuddySetup $setup "/S /D=$install"
  Assert-BuddyData 'reinstall'
  if (!(Test-Path -LiteralPath $start)) {throw 'Reinstall did not restore the shortcut'}
  $link=(New-Object -ComObject WScript.Shell).CreateShortcut($start)
  $link.TargetPath="$case\portable\GoldenSpatulaBuddy.exe"
  $link.Save()
  Invoke-BuddySetup $setup "/S /D=$install"
  Invoke-BuddySetup $uninstall "/S"
  Assert-BuddyRemoved
  if (!(Test-Path -LiteralPath $start) -or
      (New-Object -ComObject WScript.Shell).CreateShortcut($start).TargetPath -ne "$case\portable\GoldenSpatulaBuddy.exe") {throw 'Replaced shortcut was modified or deleted'}
  Remove-Item -LiteralPath $start
  Assert-BuddyData 'uninstall after reinstall'
  $install=Join-Path $case '全新安装'
  $uninstall=Join-Path $install 'Uninstall-GoldenSpatulaBuddy.exe'
  Invoke-BuddySetup $setup "/S /D=$install"
  Invoke-BuddySetup $uninstall '/S'
  Assert-BuddyRemoved
  foreach ($removed in $entry,$start,$desktop,$install) {
    if (Test-Path -LiteralPath $removed) {throw "Leftover clean installation: $removed"}
  }
  $done=$true
  Write-Output 'PASS • per-user setup, Chinese path, files, shortcut ownership, locked files, protected targets, downgrade rejection, repair, uninstall and reinstall with retained user data'
} finally {
  if ($done) { Remove-BuddyTestDirectory $work $case }
  else { Write-Warning "Inspect installer test files in $case" }
}
# Keep restart tests isolated from the release executable and production registration.
& "$PSScriptRoot/installer-update.ps1"
