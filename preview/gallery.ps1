$ErrorActionPreference="Stop"
Push-Location "$PSScriptRoot/../native"
try {
  $temp=Join-Path ([IO.Path]::GetTempPath()) ("axis-gallery-"+[guid]::NewGuid().ToString("N"))
  New-Item -ItemType Directory $temp | Out-Null
  cargo run --release --locked --offline --example gallery -- "$temp"
  if($LASTEXITCODE){ throw 'Gallery renderer failed' }
  $dest=New-Item -ItemType Directory -Path "$PSScriptRoot/../assets/gallery" -Force
  Add-Type -AssemblyName System.Drawing
  foreach ($file in Get-ChildItem -LiteralPath $temp -Filter '*.bgra') {
   $image = New-Object System.Drawing.Bitmap(512,352)
   $data=$image.LockBits([Drawing.Rectangle]::new(0,0,512,352),'WriteOnly','Format32bppArgb')
   $pixels=[IO.File]::ReadAllBytes($file.FullName)
   [Runtime.InteropServices.Marshal]::Copy($pixels,0,$data.Scan0,$pixels.Length)
   $image.UnlockBits($data)
   $image.Save((Join-Path $dest ($file.BaseName+'.png')),[Drawing.Imaging.ImageFormat]::Png)
   $image.Dispose()
   Remove-Item -LiteralPath $file.FullName
  }
  $base = Get-Content "$temp/catalog.json" -Encoding utf8 -Raw | ConvertFrom-Json
  $meshes = @(Get-Content "$dest/catalog.json" -Encoding utf8 -Raw | ConvertFrom-Json | Where-Object { $_.stl })
  $catalogJson = @($base + $meshes) | ConvertTo-Json -Depth 12
  [IO.File]::WriteAllText((Join-Path $dest.FullName 'catalog.json'),$catalogJson,[System.Text.UTF8Encoding]::new($false))
  Remove-Item -LiteralPath "$temp/catalog.json"
  Remove-Item -LiteralPath $temp
} finally { Pop-Location }

