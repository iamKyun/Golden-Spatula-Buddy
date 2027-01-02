#requires -Version 7.0
param(
  [Parameter(Mandatory)][string]$Binary,[switch]$Installer,
  [ValidateSet('beta','release','stable')][string]$Channel='beta'
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$version=(Get-Content -LiteralPath "$root/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
if ($version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+$') {throw 'Invalid base version in tauri.conf.json'}
if ($Channel -eq 'beta') {$version+='-beta'}
if ((Get-Item -LiteralPath $Binary).VersionInfo.ProductVersion -cne $version) {
  throw "Executable version does not match requested package v$version"
}
node "$PSScriptRoot/verify-icon.cjs" $Binary
if ($LASTEXITCODE -ne 0) {throw 'The application icon differs from the current artwork'}
node "$PSScriptRoot/verify-sounds.cjs" $Binary
if ($LASTEXITCODE -ne 0) {throw 'The application differs from the current sound assets'}
node "$PSScriptRoot/verify-vision.cjs" $Binary
if ($LASTEXITCODE -ne 0) {throw 'The application differs from the built-in vision models'}
$release=Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $release | Out-Null
$notices=Join-Path $release 'THIRD-PARTY-NOTICES.txt'
node "$PSScriptRoot/notices.cjs" $notices
if ($LASTEXITCODE -ne 0) {throw 'Generating dependency notices failed'}
# Never enumerate the app directory. Only named build outputs can enter a public ZIP.
$files=[ordered]@{
  'GoldenSpatulaBuddy.exe'=$Binary
  'LICENSE'="$root/LICENSE"
  'THIRD-PARTY-NOTICES.txt'=$notices
  'models/mobilenet.onnx'="$root/models/mobilenet.onnx"
  'models/说明.txt'="$root/models/说明.txt"
  'models/LICENSE-Apache-2.0.txt'="$root/models/LICENSE-Apache-2.0.txt"
}
. "$PSScriptRoot/fixtures.ps1"
$files+=Get-BuddyBuiltinFiles "$root/models/builtin"
$expected='6808afe3c911792569f84cd40e958ab2d2e4f2c87cbd0bbefd0315a410c2ea8e'
if ((Get-FileHash -LiteralPath $files['models/mobilenet.onnx']).Hash -ne $expected) {throw 'Unexpected model digest'}
$name="GoldenSpatulaBuddy-v$version-Windows-x64.zip"
$target=Join-Path $release $name
$temp=Join-Path $release "$name.new"
$stream=[IO.File]::Open($temp, [IO.FileMode]::Create, [IO.FileAccess]::ReadWrite)
try {
  $zip=[IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create,$true,[Text.Encoding]::UTF8)
  try {
    foreach($entry in $files.GetEnumerator()){
      [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$entry.Value,$entry.Key) | Out-Null
    }
  } finally {$zip.Dispose()}
} finally {$stream.Dispose()}
$zip=[IO.Compression.ZipFile]::OpenRead($temp)
try {
  if ($zip.Entries.Count -ne $files.Count) {throw 'Unexpected number of release files'}
  foreach($entry in $files.GetEnumerator()){
    $inputStream=$zip.GetEntry($entry.Key).Open()
    try {$hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($inputStream))}
    finally {$inputStream.Dispose()}
    if($hash -ne (Get-FileHash -LiteralPath $entry.Value).Hash){throw "Bad release entry $($entry.Key)"}
  }
} finally {$zip.Dispose()}
[IO.File]::Move($temp,$target,$true)
$digest=(Get-FileHash -LiteralPath $target).Hash.ToLowerInvariant()
"$digest  $name" | Set-Content -Encoding ascii -LiteralPath "$target.sha256"
Write-Output "Verified $($files.Count) files in $target"
if ($Installer) {
  & "$PSScriptRoot/installer.ps1" -Version $version -Files $files -Release $release
  node "$PSScriptRoot/verify-icon.cjs" "$release/GoldenSpatulaBuddy-v$version-Windows-x64-Setup.exe" --installer
  if ($LASTEXITCODE -ne 0) {throw 'The installer icon differs from the current artwork'}
}
