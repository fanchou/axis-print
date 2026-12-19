# Run the real Windows release without touching an open instance or its files.
[CmdletBinding(DefaultParameterSetName='Run')]
param(
  [Parameter(ParameterSetName='Run')][string]$ReleaseDir='build/windows/x64/runner/Release',
  [Parameter(ParameterSetName='Run')][ValidateRange(1,20)][int]$Rounds=1,
  [Parameter(Mandatory,ParameterSetName='Review')][string]$Review
)
$ErrorActionPreference='Stop'
function Test-GalleryResults([string]$Folder) {
  $events = Get-Content -Encoding utf8 -Raw -LiteralPath (Join-Path $Folder 'stress.json') | ConvertFrom-Json
  $last = $events[-1]
  if ($last.result -ne 'PASS' -or $last.errors.Count -ne 0 -or ($last.phases -join ',') -ne '0,1,2,3,4') { throw "Incomplete simulation in $Folder" }
  $log = Join-Path $Folder 'stress.log'
  foreach ($entry in Select-String -LiteralPath $log -Pattern 'Unhandled Exception|\[ERROR|AXTree|overflow') {
    if ($entry.Line -match 'platform_configuration.cc\(\d+\)\] Reported frame time is older than the last one; clamping\.') {
      Write-Warning $entry.Line
    } else { throw "Check $log - $($entry.Line)" }
  }
  $models = @($events | Where-Object { $_.model })
  $manifest = Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $PSScriptRoot 'assets/gallery/catalog.json') | ConvertFrom-Json
  if ($models.Count -ne $manifest.Count -or @($models.model|Sort-Object -Unique).Count -ne $manifest.Count) { throw 'Missing or repeated sample' }
  $seen = @{}
  foreach ($m in $models) {
    $match = @($manifest | Where-Object { $_.segments -eq $m.segments -and $_.layers -eq $m.layers -and $_.changes -eq $m.changes -and [math]::Abs($_.time-$m.simulatedSeconds) -le 0.51 })
    if ($match.Count -ne 1 -or $seen.ContainsKey($match[0].id) -or $m.updates -lt 2 -or $m.warnings -ne 0 -or $m.end -ne '已完成') { throw "Failed or unexpected model $($m.model)" }
    $seen[$match[0].id] = $true
  }
  foreach ($name in @('gallery','transfer','complete') + @(5..($manifest.Count - 1) | ForEach-Object { "exhibit-$_" })) {
    if ((Get-Item -LiteralPath (Join-Path $Folder "$name.png")).Length -lt 20000) { throw "Missing image $name" }
  }
  $models | Format-Table model,layers,segments,changes,warnings,updates,end
  Write-Output "PASS  $($last.frames) frames in $($last.elapsedMs) ms  $Folder"
}
Push-Location $PSScriptRoot
try {
  if ($PSCmdlet.ParameterSetName -eq 'Review') {
    Test-GalleryResults (Resolve-Path -LiteralPath $Review).Path
    return
  }
  $src = (Resolve-Path -LiteralPath $ReleaseDir).Path
  for ($n=1; $n -le $Rounds; $n++) {
    $dir = Join-Path ([IO.Path]::GetTempPath()) ('axis-qa-'+[guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $dir | Out-Null
    foreach ($file in 'axis_print.exe','axis_print_engine.dll','flutter_windows.dll','file_selector_windows_plugin.dll','data') {
      Copy-Item -LiteralPath (Join-Path $src $file) -Destination $dir -Recurse
    }
    Write-Output "Round $n / $Rounds  $dir"
    $proc = Start-Process -FilePath "$dir/axis_print.exe" -WindowStyle Hidden -WorkingDirectory $dir -ArgumentList '--stress' -RedirectStandardError "$dir/stress.log" -PassThru
    if (!$proc.WaitForExit(420000)) { throw "Timed out. Inspect test process $($proc.Id) in $dir" }
    if ($proc.ExitCode -ne 0) { throw "Review $dir/stress.json and $dir/stress.log" }
    Test-GalleryResults $dir
  }
} finally { Pop-Location }
