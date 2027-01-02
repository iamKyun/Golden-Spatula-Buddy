#requires -Version 7.0
# Exercise the actual NSIS upgrade path using tiny, versioned test apps.
# Never install a release build, touch the real uninstall entry or launch the game helper.
param(
  [ValidatePattern('^[a-z0-9-]+$')][string]$Sandbox='installer-update',
  [switch]$TestTimeout,
  [switch]$LongPath
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
. "$root/tools/fixtures.ps1"
$cache="$root/.work/installer-tools/nsis-3.13.zip"
if ((Get-FileHash -LiteralPath $cache).Hash -ne 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8') {
  throw 'Build the installer first to populate the verified NSIS compiler cache'
}
$work=Join-Path $root ".work/temp/$Sandbox"
$case=New-BuddyTestDirectory $work
$guid=[guid]::NewGuid().ToString('N')
$reg="Software\GoldenSpatulaBuddy-UpdateTest-$guid"
$entry="HKCU:\$reg"
if (Test-Path -LiteralPath $entry) {throw 'Test registry collision'}
$install=Join-Path $case '安装 目录'
if ($LongPath) {
  if ($install.Length -gt 215) {throw 'Use a shorter workspace path for the 215-character install fixture'}
  $install=$install.PadRight(215,'测')
}
$exe=Join-Path $install 'GoldenSpatulaBuddy.exe'
$flags='/S /BUDDYUPDATE'
$oldTemp=$env:TEMP,$env:TMP,$env:TMPDIR
$done=$false

function New-UpdateProbeBinary([string]$Application,[string]$Version) {
  $stub=@'
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Threading;
[assembly: AssemblyProduct("金铲铲搭子")]
[assembly: AssemblyVersion("CORE.0")]
[assembly: AssemblyInformationalVersion("VERSION")]
internal static class UpdateProbe {
    static int Main(string[] args) {
        string dir = AppDomain.CurrentDomain.BaseDirectory;
        int pid = Process.GetCurrentProcess().Id;
        if (args.Length == 0) {
            bool clean = String.IsNullOrEmpty(Environment.GetEnvironmentVariable("BUDDY_UPDATE_ROOT"))
                      && String.IsNullOrEmpty(Environment.GetEnvironmentVariable("BUDDY_UPDATE_PID"));
            File.AppendAllText(Path.Combine(dir, "starts.txt"), "VERSION " + clean + "\n");
            return 0;
        }
        string name = args[0] == "--without-event" ? null : @"Local\GoldenSpatulaBuddy.Update." + pid;
        using (var ready = new EventWaitHandle(false, EventResetMode.ManualReset, name)) {
            File.WriteAllText(Path.Combine(dir, "waiting-" + pid), "VERSION");
            if (!ready.WaitOne(60000)) return 2;
            File.WriteAllText(Path.Combine(dir, "signalled-" + pid), "VERSION");
            if (args[0] == "--cancel-update") {
                ready.Reset();
                Thread.Sleep(50000);
            }
            if (args[0] == "--short-stage" || args[0] == "--short-identity") {
                string[] staging = Directory.GetDirectories(dir, "*.tmp");
                if (staging.Length != 1) return 3;
                var damaged = args[0] == "--short-stage" ? "mobilenet.onnx" : Path.Combine("builtin", "identity.onnx");
                File.WriteAllText(Path.Combine(staging[0], "models", damaged), "short");
                return 0;
            }
            if (args[0] == "--stay-open") Thread.Sleep(50000);
            // The installer must wait for actual process exit, not just SetEvent.
            Thread.Sleep(250);
            return 0;
        }
    }
}
'@
  $source=Join-Path $case 'probe.cs'
  Set-Content -LiteralPath $source -Value ($stub.Replace('CORE',$Version.Split('-')[0]).Replace('VERSION',$Version)) -Encoding utf8BOM
  & "$env:SystemRoot/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /target:winexe "/out:$application" $source
  if ($LASTEXITCODE -ne 0) {throw 'Could not compile update test app'}
}

function New-UpdateFixture([string]$Version) {
  $payload=Join-Path $case "payload-$Version"
  New-Item -ItemType Directory -Path "$payload/models" | Out-Null
  $application=Join-Path $payload 'GoldenSpatulaBuddy.exe'
  New-UpdateProbeBinary $application $Version
  $files=@{'GoldenSpatulaBuddy.exe'=$application}
  foreach ($name in 'LICENSE','THIRD-PARTY-NOTICES.txt','models/mobilenet.onnx','models/说明.txt','models/LICENSE-Apache-2.0.txt') {
    $files[$name]=Join-Path $payload $name
    Set-Content -LiteralPath $files[$name] -Value "$name $Version" -Encoding utf8
  }
  New-Item -ItemType Directory -Path "$payload/models/builtin" | Out-Null
  foreach ($file in Get-BuddyBuiltinNames) {
    $name="models/builtin/$file"
    $files[$name]=Join-Path $payload $name
    Set-Content -LiteralPath $files[$name] -Value "$name $Version" -Encoding utf8
  }
  & "$case/tools/installer.ps1" -Version $Version -Files $files -Release "$case/dist" | Out-Host
  return (Join-Path $case "dist/GoldenSpatulaBuddy-v$Version-Windows-x64-Setup.exe")
}

function New-IsolatedSource {
  foreach ($dir in 'tools','src-tauri/icons','.work/installer-tools','dist','start','desktop','temp','decoy') {
    New-Item -ItemType Directory -Path "$case/$dir" | Out-Null
  }
  Copy-Item -LiteralPath $cache -Destination "$case/.work/installer-tools/"
  Copy-Item -LiteralPath "$root/tools/fixtures.ps1","$root/tools/installer.ps1" -Destination "$case/tools/"
  Copy-Item -LiteralPath "$root/src-tauri/icons/icon.ico" -Destination "$case/src-tauri/icons/"
  $source=Get-Content -LiteralPath "$root/tools/installer.nsi" -Raw
  $source=$source.Replace('Software\Microsoft\Windows\CurrentVersion\Uninstall\GoldenSpatulaBuddy',$reg)
  $source=$source.Replace('$SMPROGRAMS',"$case\start").Replace('$DESKTOP',"$case\desktop")
  $source=$source.Replace('$LOCALAPPDATA\Programs\GoldenSpatulaBuddy',"$case\default")
  $source=$source.Replace('  ReadRegStr $0 HKLM "${WEBVIEW}" "pv"','  StrCpy $0 "1.0.0.0"')
  $source=$source.Replace('  ReadRegStr $1 HKCU "${WEBVIEW}" "pv"','  StrCpy $1 ""')
  $source=$source.Replace('    ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/"','')
  $source=$source -replace '(?m)^!define WEBVIEW .*$',''
  $source=$source.Replace('MessageBox MB_ICONSTOP|MB_OK "$UpdateFailure"','DetailPrint "$UpdateFailure"')
  if ($source -match 'Software\\Microsoft|HKLM|\$\{WEBVIEW\}|\$SMPROGRAMS|\$DESKTOP|\$LOCALAPPDATA|ExecShell' -or
      !$source.Contains('!define ARP "'+$reg+'"') -or !$source.Contains('BUDDYUPDATE') -or
      !$source.Contains('InstallDir "'+$case+'\default"')) {throw 'Installer isolation failed'}
  foreach ($line in $source -split [char]10) {
    if ($line.Contains('HKCU') -and !$line.Contains('HKCU "${ARP}"')) {throw 'Unexpected registry target'}
    if ($line.TrimStart().StartsWith('MessageBox ') -and !$line.Contains('/SD ')) {throw 'Unexpected interactive prompt'}
  }
  Set-Content -LiteralPath "$case/tools/installer.nsi" -Value $source -Encoding utf8
}

function Invoke-UpdateFixture([string]$Setup,[string]$Arguments,[int]$Expected,[int]$Owner=0,[string]$Target=$install) {
  $start=[Diagnostics.ProcessStartInfo]::new($Setup,$Arguments)
  $start.UseShellExecute=$false
  $start.WindowStyle='Hidden'
  $start.WorkingDirectory=$case
  $start.Environment['BUDDY_UPDATE_ROOT']=$Target
  $start.Environment['BUDDY_UPDATE_PID']="$Owner"
  $process=[Diagnostics.Process]::Start($start)
  try {
    if (!$process.WaitForExit(60000)) {
      $process.Kill()
      $process.WaitForExit()
      throw "Installer did not exit: $Arguments"
    }
    if ($process.ExitCode -ne $Expected) {
      throw "Installer $Arguments exited $($process.ExitCode), expected $Expected"
    }
  } finally { $process.Dispose() }
}

function Start-UpdateProbe([string]$Path,[string]$Argument='--await-installer') {
  $dir=Split-Path -Parent $Path
  $app=Start-Process -FilePath $Path -ArgumentList $Argument -WorkingDirectory $dir -WindowStyle Hidden -PassThru
  $until=[DateTime]::UtcNow.AddSeconds(10)
  do {
    if ($app.HasExited) {throw 'Update probe exited before handshake'}
    if (Test-Path -LiteralPath "$dir/waiting-$($app.Id)") {return $app}
    Start-Sleep -Milliseconds 40
  } while ([DateTime]::UtcNow -lt $until)
  $app.Kill()
  throw 'Timed out starting the test application'
}

function Stop-UpdateProbe([Diagnostics.Process]$App) {
  if ($App) {
    if (!$App.HasExited) {$App.Kill();$App.WaitForExit()}
    $App.Dispose()
  }
}

function Assert-InstalledVersion([string]$Version) {
  $info=Get-ItemProperty -LiteralPath $entry
  if ($info.InstallLocation -ne $install -or $info.DisplayVersion -cne $Version -or
      (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -cne $Version) {throw 'Incorrect test registration or executable'}
  foreach ($file in Get-ChildItem -LiteralPath "$case/payload-$Version" -Recurse -File) {
    $relative=[IO.Path]::GetRelativePath("$case/payload-$Version",$file.FullName)
    if ((Get-FileHash -LiteralPath (Join-Path $install $relative)).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {
      throw "Unexpected installed payload: $relative"
    }
  }
  if ([IO.File]::ReadAllText("$install/profile/rosters.json") -cne $personal) {throw 'Personal rosters changed'}
  if (Get-ChildItem -LiteralPath $install -Directory -Force | Where-Object Name -NotIn 'models','profile') {
    throw 'The installer left a staging directory behind'
  }
}

function Assert-InAppUpgrade([string]$Setup,[string]$Version) {
  if (Test-Path -LiteralPath $starts) {throw 'Ordinary /S or a rejected update launched the application'}
  $app=Start-UpdateProbe $exe
  try {
    Invoke-UpdateFixture $Setup $flags 0 $app.Id
    if (!$app.WaitForExit(3000) -or $app.ExitCode -ne 0 -or !(Test-Path -LiteralPath "$install/signalled-$($app.Id)")) {
      throw 'Installer did not wait for the old application to close'
    }
  } finally { Stop-UpdateProbe $app }
  $until=[DateTime]::UtcNow.AddSeconds(10)
  while (!(Test-Path -LiteralPath $starts) -and [DateTime]::UtcNow -lt $until) { Start-Sleep -Milliseconds 50 }
  Start-Sleep -Milliseconds 300
  Assert-InstalledVersion $Version
  if (Test-Path -LiteralPath $shortcut) {throw 'In-app update recreated a removed shortcut'}
  if ([IO.File]::ReadAllText($starts) -cne "$Version True`n") {throw 'New app did not restart exactly once with a clean environment'}
}

function Assert-RegistrationRejected([string]$Setup,[string]$Version) {
  $original=(Get-ItemProperty -LiteralPath $entry).DisplayVersion
  Set-ItemProperty -LiteralPath $entry -Name DisplayVersion -Value $Version
  try {
    Invoke-UpdateFixture $Setup '/S' 9
    if ((Get-ItemProperty -LiteralPath $entry).DisplayVersion -cne $Version) {throw 'Rejected setup changed the registration'}
  } finally { Set-ItemProperty -LiteralPath $entry -Name DisplayVersion -Value $original }
  Assert-InstalledVersion $original
}

try {
  New-IsolatedSource
  $env:TEMP=$env:TMP=$env:TMPDIR=Join-Path $case 'temp'
  $oldVersion='1.3.4-alpha'
  $old=New-UpdateFixture $oldVersion
  $new=New-UpdateFixture '1.3.4'
  Invoke-UpdateFixture $new $flags 10
  $decoy=Join-Path $case 'decoy/GoldenSpatulaBuddy.exe'
  Copy-Item -LiteralPath "$case/payload-$oldVersion/GoldenSpatulaBuddy.exe" -Destination $decoy
  $wrong=Start-UpdateProbe $decoy
  try { Invoke-UpdateFixture $new $flags 5 $wrong.Id }
  finally { Stop-UpdateProbe $wrong }
  foreach ($target in $entry,$install,"$case/default") {
    if (Test-Path -LiteralPath $target) {throw 'Unregistered update created a new installation'}
  }
  Invoke-UpdateFixture $old "/S /D=$install" 0
  $legacyGuide=Join-Path $install '使用说明.md'
  if (Test-Path -LiteralPath $legacyGuide) {throw 'Fresh install included a retired guide'}
  $personal='{"schema":1,"seasons":{"19":{"records":[],"imported":["mine-removed"]}}}'
  New-Item -ItemType Directory -Path "$install/profile" | Out-Null
  Set-Content -LiteralPath "$install/profile/rosters.json" -Value $personal -Encoding utf8 -NoNewline
  Assert-InstalledVersion $oldVersion
  $legacyModels='models/vision-auto/active.json','models/identity/identity.json','models/vision/manifest.json'
  foreach ($file in $legacyModels) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent "$install/$file") | Out-Null
    Set-Content -LiteralPath "$install/$file" -Value 'personal' -NoNewline
  }
  $starts=Join-Path $install 'starts.txt'
  $shortcut=Join-Path $case 'start/金铲铲搭子.lnk'
  if (!(Test-Path -LiteralPath $shortcut)) {throw 'Expected test shortcut missing'}
  # In-app updates must preserve the user's choice to remove a shortcut.
  Remove-Item -LiteralPath $shortcut
  $wrong=Start-UpdateProbe $decoy
  try {
    Invoke-UpdateFixture $new $flags 10 $wrong.Id
    [IO.File]::Move($exe,"$exe.saved")
    try { Invoke-UpdateFixture $new $flags 5 $wrong.Id }
    finally { [IO.File]::Move("$exe.saved",$exe) }
    if ($wrong.HasExited -or (Test-Path -LiteralPath "$case/decoy/signalled-$($wrong.Id)")) {throw 'Wrong process was signalled'}
  } finally { Stop-UpdateProbe $wrong }
  $missing=Start-UpdateProbe $exe '--without-event'
  try {
    Invoke-UpdateFixture $new $flags 10 $missing.Id
    if ($missing.HasExited) {throw 'Unconfirmed application exited'}
  } finally { Stop-UpdateProbe $missing }
  $app=Start-UpdateProbe $exe
  try {
    Invoke-UpdateFixture $new $flags 4 $app.Id "$case\decoy"
    Invoke-UpdateFixture $new "$flags /D=$case\decoy" 4 $app.Id
    Invoke-UpdateFixture $new "$flags /EXTRA" 10 $app.Id
    # Even valid inherited environment values do not authorize a bare /S to take over.
    Invoke-UpdateFixture $new '/S' 3 $app.Id
    foreach ($file in '.GoldenSpatulaBuddy.ini','Uninstall-GoldenSpatulaBuddy.exe') {
      $file=Join-Path $install $file
      [IO.File]::Move($file,"$file.saved")
      try { Invoke-UpdateFixture $new $flags 5 $app.Id }
      finally { [IO.File]::Move("$file.saved",$file) }
    }
    if ($app.HasExited -or (Test-Path -LiteralPath "$install/signalled-$($app.Id)")) {throw 'Invalid update shut down the old application'}
  } finally { Stop-UpdateProbe $app }
  # A file in place of a model directory must not lead to a partially written app.
  foreach ($relative in 'models','models/builtin') {
    $folder=(Resolve-Path -LiteralPath (Join-Path $install $relative)).ProviderPath
    $saved=[IO.Path]::GetFullPath((Join-Path $case 'saved-models'))
    if ($folder -cne [IO.Path]::GetFullPath((Join-Path $install $relative)) -or
        [IO.Path]::GetDirectoryName($saved) -cne $case -or
        ((Get-Item -LiteralPath $folder).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
      throw 'Unexpected test model directory'
    }
    [IO.Directory]::Move($folder,$saved)
    try {
      Set-Content -LiteralPath $folder -Value 'occupied' -NoNewline
      Invoke-UpdateFixture $new '/S' 5
      $app=Start-UpdateProbe $exe
      try {
        Invoke-UpdateFixture $new $flags 5 $app.Id
        if ($app.HasExited -or (Test-Path -LiteralPath "$install/signalled-$($app.Id)")) {
          throw 'Model directory conflict shut down the running application'
        }
      } finally { Stop-UpdateProbe $app }
      if ([IO.File]::ReadAllText($folder) -cne 'occupied') {throw 'Overwritten model directory placeholder'}
    } finally {
      if (Test-Path -LiteralPath $folder -PathType Leaf) {Remove-Item -LiteralPath $folder}
      [IO.Directory]::Move($saved,$folder)
    }
    Assert-InstalledVersion $oldVersion
  }
  # Sharing for read/write still denies the delete access needed by MoveFileEx.
  foreach ($target in "$install/models/mobilenet.onnx","$install/models/builtin/onnxruntime.dll",$exe,"$install/LICENSE") {
    $app=Start-UpdateProbe $exe
    try {
      $share=if ($target.EndsWith('LICENSE')) {'ReadWrite'} else {'Read'}
      $handle=[IO.File]::Open($target,'Open','Read',$share)
      try { Invoke-UpdateFixture $new $flags 3 $app.Id }
      finally { $handle.Dispose() }
    } finally { Stop-UpdateProbe $app }
    Assert-InstalledVersion $oldVersion
  }
  # A match may have started while setup was checking and extracting files.
  $app=Start-UpdateProbe $exe '--cancel-update'
  try {
    Invoke-UpdateFixture $new $flags 10 $app.Id
    if ($app.HasExited -or !(Test-Path -LiteralPath "$install/signalled-$($app.Id)")) {
      throw 'Unexpected handoff after cancelling an in-progress update'
    }
    Assert-InstalledVersion $oldVersion
  } finally { Stop-UpdateProbe $app }
  # A staged file becoming incomplete during handoff must not cause a partial upgrade.
  foreach ($damage in '--short-stage','--short-identity') {
    $app=Start-UpdateProbe $exe $damage
    try {
      Invoke-UpdateFixture $new $flags 7 $app.Id
      if (!$app.WaitForExit(3000) -or $app.ExitCode -ne 0) {throw 'Failed to prepare the incomplete staged model'}
      Assert-InstalledVersion $oldVersion
    } finally { Stop-UpdateProbe $app }
  }
  if ($TestTimeout) {
    $app=Start-UpdateProbe $exe '--stay-open'
    try {
      Invoke-UpdateFixture $new $flags 3 $app.Id
      if ($app.HasExited -or !(Test-Path -LiteralPath "$install/signalled-$($app.Id)")) {
        throw 'Installer did not wait for the test process or forcibly terminated it'
      }
      Assert-InstalledVersion $oldVersion
      Write-Output 'PASS • unresponsive process kept running, no files replaced after handshake timeout'
    } finally { Stop-UpdateProbe $app }
  }
  # Earlier installations have no application-owned model directory.
  foreach ($name in Get-BuddyBuiltinNames) {
    Remove-Item -LiteralPath "$install/models/builtin/$name"
  }
  [IO.Directory]::Delete("$install/models/builtin",$false)
  Assert-InAppUpgrade $new '1.3.4'
  $app=Start-UpdateProbe $exe
  try {
    Invoke-UpdateFixture $old $flags 9 $app.Id
    if ($app.HasExited -or (Test-Path -LiteralPath "$install/signalled-$($app.Id)")) {throw 'Downgrade shut down a newer app'}
  } finally { Stop-UpdateProbe $app }
  # A same-version repair must restore a missing model even after a successful upgrade.
  Remove-Item -LiteralPath "$install/models/builtin/identity.onnx"
  Invoke-UpdateFixture $new '/S' 0
  Start-Sleep -Milliseconds 500
  Assert-InstalledVersion '1.3.4'
  if ([IO.File]::ReadAllText($starts) -cne "1.3.4 True`n") {throw 'Ordinary silent repair unexpectedly restarted the app'}
  Write-Output 'PASS • isolated silent in-app update, handshake, exact restart, preserved rosters, rejected path, process, file lock and downgrade'

  $alpha=New-UpdateFixture '1.3.5-alpha'
  $beta=New-UpdateFixture '1.3.5-beta'
  $stable=New-UpdateFixture '1.3.5'
  foreach ($bad in '1.3.5-BETA','1.3.5-alpha.1','1.3.5-rc','1.3.5-','1.03.5','1..5','1.3.5.0','0.65536.0',"1.3.5`n") {
    try {
      & "$case/tools/installer.ps1" -Version $bad -Files @{} -Release "$case/dist"
      throw "Invalid package version accepted: $bad"
    } catch { if ($_.Exception.Message -cne 'Invalid installer version') {throw} }
    Assert-RegistrationRejected $stable $bad
  }
  # A manually replaced EXE must be checked independently of a valid registration.
  [IO.File]::Move($exe,"$exe.saved")
  try {
    New-UpdateProbeBinary $exe '1.3.5-BETA'
    Invoke-UpdateFixture $stable '/S' 9
  } finally { [IO.File]::Move("$exe.saved",$exe,$true) }
  Assert-InstalledVersion '1.3.4'
  # An old installation may still contain the retired guide. Preserve any edits.
  Set-Content -LiteralPath $legacyGuide -Value 'legacy personal copy' -NoNewline
  Remove-Item -LiteralPath $starts
  Invoke-UpdateFixture $alpha '/S' 0
  Assert-InstalledVersion '1.3.5-alpha'
  Invoke-UpdateFixture $new '/S' 9
  Assert-RegistrationRejected $alpha '1.3.5-beta'
  Invoke-UpdateFixture $beta '/S' 0
  Invoke-UpdateFixture $beta '/S' 0
  Assert-InstalledVersion '1.3.5-beta'
  Invoke-UpdateFixture $alpha '/S' 9
  Assert-RegistrationRejected $alpha '1.3.5-alpha'
  Remove-Item -LiteralPath $shortcut
  Assert-InAppUpgrade $stable '1.3.5'
  Invoke-UpdateFixture $beta '/S' 9
  Invoke-UpdateFixture $alpha '/S' 9
  Assert-RegistrationRejected $beta '1.3.5-beta'
  if ([IO.File]::ReadAllText($legacyGuide) -cne 'legacy personal copy') {throw 'Upgrade changed the retired guide'}
  # Run an isolated copy synchronously so the uninstaller can remove its original.
  $uninstall=Join-Path $install 'Uninstall-GoldenSpatulaBuddy.exe'
  $copy=Join-Path $case 'temp/uninstall-probe.exe'
  Copy-Item -LiteralPath $uninstall -Destination $copy
  Invoke-UpdateFixture $copy "/S _?=$install" 0
  if ((Test-Path -LiteralPath $entry) -or (Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $uninstall) -or
      [IO.File]::ReadAllText($legacyGuide) -cne 'legacy personal copy' -or
      [IO.File]::ReadAllText("$install/profile/rosters.json") -cne $personal) {throw 'Unexpected files after isolated uninstall'}
  if (Test-Path -LiteralPath "$install/models/builtin") { throw 'Built-in models remain after uninstall' }
  foreach ($file in $legacyModels) {
    if ([IO.File]::ReadAllText("$install/$file") -cne 'personal') {throw "Manual model or legacy cache changed: $file"}
  }
  Invoke-UpdateFixture $stable "/S /D=$install" 0
  Assert-InstalledVersion '1.3.5'
  if ([IO.File]::ReadAllText($legacyGuide) -cne 'legacy personal copy') {throw 'Reinstall changed the retired guide'}
  Write-Output 'PASS • alpha and beta to stable, channel order, same-version repair, strict registry and EXE checks, preserved legacy guide'
  if ($LongPath) {Write-Output 'PASS • 215-character installation path, staged upgrade and uninstall'}
  $done=$true
} finally {
  $env:TEMP,$env:TMP,$env:TMPDIR=$oldTemp
  if ($entry -ceq "HKCU:\Software\GoldenSpatulaBuddy-UpdateTest-$guid" -and (Test-Path -LiteralPath $entry)) {
    Remove-Item -LiteralPath $entry -Force
  }
  if ($done) {Remove-BuddyTestDirectory $work $case}
  else {Write-Warning "Inspect isolated update fixtures in $case"}
}
