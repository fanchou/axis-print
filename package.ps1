param([switch]$Verify, [string]$ReleaseDir='build/windows/x64/runner/Release')
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
  $release = (Resolve-Path $ReleaseDir).Path
  $dist = Join-Path $PSScriptRoot 'build/AXIS-Print-v2.0.0-Windows-x64.zip'
  $source = Join-Path $PSScriptRoot 'build/AXIS-Print-v2.0.0-Source.zip'
  $files = @( 'axis_print.exe','axis_print_engine.dll','flutter_windows.dll','file_selector_windows_plugin.dll','data' ) | ForEach-Object { Join-Path $release $_ }
  Compress-Archive -LiteralPath ($files + @('README.md','examples')) -DestinationPath $dist -Force
  $root = (Get-Location).Path
  $archive = [IO.Compression.ZipFile]::Open($source+'.new', 'Create')
  try {
    $items = @(Get-Item 'pubspec.yaml','pubspec.lock','analysis_options.yaml','README.md','.gitignore','build.ps1','build-macos.sh','package.ps1','package-macos.sh','verify-gallery.ps1','native/Cargo.toml','native/Cargo.lock','windows/CMakeLists.txt','windows/.gitignore','windows/flutter/CMakeLists.txt','preview/frames.ps1','preview/gallery.ps1')
    $items += Get-ChildItem 'blender' -File
    $items += Get-ChildItem '.github','assets','lib','macos','test','examples','review','native/examples','native/src','native/tests','windows/runner' -File -Recurse | Where-Object { $_.FullName -notmatch '\\macos\\Flutter\\ephemeral\\' }
    foreach ($file in $items) {
      $entry = $file.FullName.Substring($root.Length+1).Replace('\','/')
      [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$file.FullName,$entry) | Out-Null
    }
  } finally { $archive.Dispose() }
  Move-Item -LiteralPath ($source+'.new') -Destination $source -Force
  if ($Verify) {
    $folder=Join-Path $root ('build/check-'+[Guid]::NewGuid().ToString('N').Substring(0,8))
    Expand-Archive -LiteralPath $dist -DestinationPath $folder
    $child=Start-Process -FilePath "$folder/axis_print.exe" -WindowStyle Hidden -ArgumentList '--preview','--verify' -WorkingDirectory $folder -RedirectStandardError "$folder/session.log" -PassThru
    $null = $child.Handle
    if (-not $child.WaitForExit(45000)) { throw 'Release verification timed out' }
    $child.WaitForExit()
    if ($child.ExitCode -ne 0 -or !(Test-Path -LiteralPath "$folder/check.txt")) { throw "Release verification failed (exit=$($child.ExitCode))" }
    $rows=Get-Content -LiteralPath "$folder/check.txt" -Encoding utf8
    if ($rows.Count -ne 7 -or (Select-String -Path "$folder/session.log" -Pattern '\[ERROR|Unhandled Exception')) {throw 'Review release frames and log'}
    foreach ($file in 'console','rack','machine','tip','layer','feed','start','play'){
      if ((Get-Item "$folder/$file.png").Length -lt 20000) { throw "Missing preview $file" }
      Copy-Item -LiteralPath "$folder/$file.png" -Destination "preview/$file.png"
    }
    Copy-Item -LiteralPath "$folder/check.txt" -Destination 'preview/check.txt'
    Write-Output $rows
    Write-Output "Verified in $folder"
  }
  Get-FileHash -LiteralPath $dist,$source | ForEach-Object { "$($_.Hash)  $([IO.Path]::GetFileName($_.Path))" } | Set-Content build/SHA256SUMS.txt -Encoding ascii
  Get-Item -LiteralPath $dist,$source | Format-Table Name,Length
} finally { Pop-Location }
