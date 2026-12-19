Add-Type -AssemblyName System.Drawing
foreach ($file in Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.rgba') {
 $image = New-Object System.Drawing.Bitmap(1024,720)
 $data=$image.LockBits([Drawing.Rectangle]::new(0,0,1024,720),'WriteOnly','Format32bppArgb')
 $pixels=[IO.File]::ReadAllBytes($file.FullName)
 [Runtime.InteropServices.Marshal]::Copy($pixels,0,$data.Scan0,$pixels.Length)
 $image.UnlockBits($data)
 $image.Save([IO.Path]::ChangeExtension($file.FullName,"png"),[Drawing.Imaging.ImageFormat]::Png)
 $image.Dispose()
}
