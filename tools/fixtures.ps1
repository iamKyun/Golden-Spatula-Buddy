#requires -Version 7.0
# Keep the release, desktop test inputs and local profiles separate.
function Copy-BuddyLibrary {
  param([string]$Source,[string]$Destination)
  $library = Join-Path $Source 'library.json'
  $set = (Get-Content -LiteralPath $library -Raw | ConvertFrom-Json -AsHashtable).set
  if ("$set" -notmatch '^[1-9][0-9]{0,2}$') {throw 'Invalid season in library.json'}
  $images = New-Item -ItemType Directory -Force -Path "$Destination/img"
  Copy-Item -LiteralPath $library -Destination $Destination -Force
  if (Test-Path -LiteralPath "$Source/knowledge.sqlite3" -PathType Leaf) {
    Copy-Item -LiteralPath "$Source/knowledge.sqlite3" -Destination $Destination -Force
  }
  if (Test-Path -LiteralPath "$Source/img" -PathType Container) {
    Get-ChildItem -LiteralPath "$Source/img" -File -Filter '*.png' |
      Where-Object { !$_.LinkType -and $_.Name -cmatch "^$set-[hti][0-9]{1,12}\.png$" } |
      Copy-Item -Destination $images.FullName -Force
  }
}

function Copy-BuddyBaseModels {
  param([string]$Source,[string]$Destination)
  New-Item -ItemType Directory -Force -Path $Destination | Out-Null
  Copy-Item -LiteralPath "$Source/mobilenet.onnx","$Source/说明.txt","$Source/LICENSE-Apache-2.0.txt" -Destination $Destination -Force
}

# Fixed application files only. Personal models, caches and training runs are never enumerated.
function Get-BuddyBuiltinNames {
  'manifest.json','names.json','names.onnx','board.onnx','rec.onnx',
  'identity.json','identity.onnx','augments.json','augments.onnx','onnxruntime.dll',
  'Apache-2.0.txt','MIT.txt','Ultralytics-AGPL-3.0.txt','ORT-LICENSE.txt',
  'ORT-Privacy.md','ORT-ThirdPartyNotices.txt','README.md','source.zip'
}

function Get-BuddyBuiltinFiles([string]$Source) {
  $names=Get-BuddyBuiltinNames
  $manifest=Get-Content -LiteralPath "$Source/manifest.json" -Raw | ConvertFrom-Json -AsHashtable
  $inputs=$names | Where-Object { $_ -cne 'manifest.json' }
  if ($manifest.Count -ne $inputs.Count -or (Compare-Object $inputs @($manifest.Keys) -CaseSensitive)) {
    throw 'Unexpected built-in vision manifest'
  }
  $files=[ordered]@{}
  foreach ($file in $names) {
    $item=Get-Item -LiteralPath (Join-Path $Source $file)
    if ($item.LinkType -or $item.PSIsContainer -or $item.Length -lt 1 -or $item.Length -gt 32MB) {
      throw "Invalid built-in vision file: $file"
    }
    if ($file -cne 'manifest.json' -and (Get-FileHash -LiteralPath $item.FullName).Hash -ne $manifest[$file]) {
      throw "Unexpected built-in vision digest: $file"
    }
    $files["models/builtin/$file"]=$item.FullName
  }
  return $files
}

function Copy-BuddyBuiltinModels([string]$Source,[string]$Destination) {
  $files=Get-BuddyBuiltinFiles $Source
  New-Item -ItemType Directory -Force -Path $Destination | Out-Null
  foreach ($file in $files.Values) {
    Copy-Item -LiteralPath $file -Destination $Destination -Force
  }
}

function New-BuddyTestDirectory {
  param([string]$Work)
  $path = Join-Path $Work ('temp/buddy-test-' + [guid]::NewGuid().ToString('N'))
  (New-Item -ItemType Directory -Path $path -ErrorAction Stop).FullName
}

function Remove-BuddyTestDirectory {
  param([string]$Work,[string]$Directory)
  $parent = (Resolve-Path -LiteralPath "$Work/temp" -ErrorAction Stop).ProviderPath
  # Windows can briefly retain the test executable after WaitForExit succeeds.
  # Revalidate the directory on each attempt and retry only sharing/lock violations.
  for ($attempt=0; ; $attempt++) {
    $item = Get-Item -LiteralPath (Resolve-Path -LiteralPath $Directory -ErrorAction Stop).ProviderPath -Force -ErrorAction Stop
    if (!$item.PSIsContainer -or $item.Parent.FullName -ne $parent -or $item.Name -cnotmatch '^buddy-test-[a-f0-9]{32}$' -or
        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
      throw 'Refusing to remove a directory outside the temporary desktop test area.'
    }
    try {
      Remove-Item -LiteralPath $item.FullName -Recurse -Force -ErrorAction Stop
      return
    } catch [System.IO.IOException] {
      if ($attempt -ge 5 -or ($_.Exception.HResult -band 0xffff) -notin 32,33) {throw}
      Start-Sleep -Milliseconds (100 -shl $attempt)
    }
  }
}

function Initialize-BuddySmoke {
  param([string]$Work,[string]$Directory)
  if (Get-ChildItem -LiteralPath $Directory -Force | Select-Object -First 1) {
    throw 'Desktop tests require an empty directory.'
  }
  Copy-BuddyLibrary "$Work/sync-test" "$Directory/data"
  Copy-Item -LiteralPath "$Work/full-sim.png" -Destination "$Directory/data/fixture.png"
  Copy-Item -LiteralPath "$Work/test-2560-1.png" -Destination "$Directory/data/clipboard.png"
  if (Test-Path -LiteralPath "$Work/lineup-2k.png" -PathType Leaf) {
    Copy-Item -LiteralPath "$Work/lineup-2k.png" -Destination "$Directory/data"
  }
  Copy-BuddyBaseModels "$PSScriptRoot/../models" "$Directory/models"
  Copy-BuddyBuiltinModels "$PSScriptRoot/../models/builtin" "$Directory/models/builtin"
  $packs = [ordered]@{
    vision = @('manifest.json','names.json','names.onnx','board.onnx','rec.onnx','onnxruntime.dll')
    identity = @('identity.json','identity.onnx')
    augments = @('augments.json','augments.onnx')
  }
  foreach ($name in $packs.Keys) {
    $source = Join-Path $Work "models/$name"
    $files = $packs[$name] | ForEach-Object { Join-Path $source $_ }
    if ($files.Where({!(Test-Path -LiteralPath $_ -PathType Leaf)},'First').Count) {continue}
    $dest = New-Item -ItemType Directory -Path "$Directory/models/$name"
    Copy-Item -LiteralPath $files -Destination $dest.FullName
  }
  if ((Test-Path -LiteralPath "$Directory/models/augments") -and
      !(Test-Path -LiteralPath "$Directory/models/vision") -and
      (Test-Path -LiteralPath "$Work/models/augments/onnxruntime.dll" -PathType Leaf)) {
    Copy-Item -LiteralPath "$Work/models/augments/onnxruntime.dll" -Destination "$Directory/models/augments"
  }
  if (Test-Path -LiteralPath "$Work/ml/qq19/official.json" -PathType Leaf) {
    Copy-Item -LiteralPath "$Work/ml/qq19/official.json" -Destination "$Directory/data"
  }
}
