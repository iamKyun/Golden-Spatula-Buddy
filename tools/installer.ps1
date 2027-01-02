#requires -Version 7.0
param(
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory)][System.Collections.IDictionary]$Files,
  [Parameter(Mandatory)][string]$Release
)
$ErrorActionPreference='Stop'
$core=$Version.Split('-')[0]
if ($Version -cnotmatch '\A(0|[1-9][0-9]{0,4})(\.(0|[1-9][0-9]{0,4})){2}(-alpha|-beta)?\z' -or
    $core.Split('.').Where({[int]$_ -gt 65535}).Count) {
  throw 'Invalid installer version'
}
$root=Split-Path -Parent $PSScriptRoot
$work=Join-Path $root '.work'
. "$PSScriptRoot/fixtures.ps1"
$dir=New-BuddyTestDirectory $work
$compiler='nsis-3.13'
$archive="$work/installer-tools/$compiler.zip"
$sha='ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8'
try {
  # Match the NSIS File directives exactly, including when called outside package.ps1.
  $required='GoldenSpatulaBuddy.exe','LICENSE','THIRD-PARTY-NOTICES.txt',
    'models/mobilenet.onnx','models/说明.txt','models/LICENSE-Apache-2.0.txt'
  $required+=@(Get-BuddyBuiltinNames | ForEach-Object { "models/builtin/$_" })
  if ($Files.Count -ne $required.Count -or (Compare-Object $required @($Files.Keys) -CaseSensitive)) {
    throw 'Unexpected installer file list'
  }
  $app=(Get-Item -LiteralPath $Files['GoldenSpatulaBuddy.exe']).VersionInfo
  if ($app.ProductName -ne '金铲铲搭子' -or $app.ProductVersion -cne $Version) {throw 'Invalid installer application or version'}
  $modelSize=(Get-Item -LiteralPath $Files['models/mobilenet.onnx']).Length
  if (!(Test-Path -LiteralPath $archive -PathType Leaf)) {
    $download=Join-Path $dir "$compiler.zip"
    $url="https://github.com/tauri-apps/binary-releases/releases/download/$compiler/$compiler.zip"
    Invoke-WebRequest -Uri $url -OutFile $download -TimeoutSec 120 -MaximumRetryCount 2
    if ((Get-FileHash -LiteralPath $download).Hash -ne $sha) {throw 'Unexpected NSIS download digest'}
    New-Item -ItemType Directory -Force -Path "$work/installer-tools" | Out-Null
    [IO.File]::Copy($download,$archive,$false)
  }
  if ((Get-FileHash -LiteralPath $archive).Hash -ne $sha) {throw "Unexpected NSIS compiler archive: $archive"}
  Expand-Archive -LiteralPath $archive -DestinationPath $dir
  $payload=Join-Path $dir 'payload'
  New-Item -ItemType Directory -Path "$payload/models/builtin" | Out-Null
  $size=0
  foreach ($entry in $Files.GetEnumerator()) {
    $file=Get-Item -LiteralPath $entry.Value
    $size+=$file.Length
    Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $payload $entry.Key)
  }
  # Generate NSIS directives from the same literal allowlist as the portable ZIP.
  # Only compile fixed internal names and numeric lengths, never paths from a manifest.
  $macros=@('!macro BuiltinFiles action prefix')
  $sizes=@('!macro CheckBuiltinSizes')
  foreach ($name in Get-BuddyBuiltinNames) {
    $bytes=(Get-Item -LiteralPath $Files["models/builtin/$name"]).Length
    $macros+='  !insertmacro ${action} "${prefix}models\builtin\'+$name+'"'
    $sizes+='  !insertmacro CheckSize "models\builtin\'+$name+'" '+$bytes
  }
  ($macros + '!macroend' + $sizes + '!macroend') | Set-Content -Encoding utf8 -LiteralPath "$payload/builtin.nsh"
  $name="GoldenSpatulaBuddy-v$Version-Windows-x64-Setup.exe"
  $output=Join-Path $dir $name
  $icon=Join-Path $root 'src-tauri/icons/icon.ico'
  $options=@('/V2','/WX','/INPUTCHARSET','UTF8',"/DVERSION=$Version","/DVERSION_CORE=$core","/DPAYLOAD=$payload","/DMODEL_BYTES=$modelSize",
    "/DOUTPUT=$output","/DAPPICON=$icon","/DSIZE_KB=$([Math]::Ceiling($size/1024))")
  & "$dir/$compiler/Bin/makensis.exe" @options "$PSScriptRoot/installer.nsi"
  if ($LASTEXITCODE -ne 0) {throw "NSIS exited $LASTEXITCODE"}
  $setup=(Get-Item -LiteralPath $output).VersionInfo
  if ($setup.ProductVersion -cne $Version -or $setup.FileVersion -cne $Version -or
      $setup.ProductVersionRaw.ToString() -cne "$core.0") {throw 'Invalid setup version'}
  $target=Join-Path $Release $name
  $digest=(Get-FileHash -LiteralPath $output).Hash.ToLowerInvariant()
  [IO.File]::Move($output,$target,$true)
  "$digest  $name" | Set-Content -Encoding ascii -LiteralPath "$target.sha256"
  Write-Output "Verified installer $target"
} finally {
  Remove-BuddyTestDirectory $work $dir
}
