# Regenerate the tiny HUD digit atlas from locally installed fonts. No game frames are included.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$atlas = [Collections.Generic.List[byte]]::new()
foreach ($name in 'Segoe UI','Arial','Microsoft YaHei UI','Georgia','Tahoma','Trebuchet MS','Times New Roman','Verdana') {
 foreach ($style in 'Bold','Regular') {
    $font=[System.Drawing.Font]::new($name,34,[System.Drawing.FontStyle]$style,[System.Drawing.GraphicsUnit]::Pixel)
    foreach($digit in 0..9){
       $surface=[System.Drawing.Bitmap]::new(56,56)
       $paint=[System.Drawing.Graphics]::FromImage($surface)
       $paint.Clear([Drawing.Color]::Black)
       $paint.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit
       $paint.DrawString("$digit",$font,[Drawing.Brushes]::White,2,2)
       $x0=$y0=56
       $x1=$y1=0
       for($y=0;$y -lt 56;$y++){for($x=0;$x -lt 48;$x++){
          if($surface.GetPixel($x,$y).R -ge 128){
            $x0=[Math]::Min($x0,$x);$x1=[Math]::Max($x1,$x)
            $y0=[Math]::Min($y0,$y);$y1=[Math]::Max($y1,$y)
          }
       }}
       $atlas.Add([byte](100*($x1-$x0+1)/($y1-$y0+1)))
       for($y=0;$y -lt 16;$y++){for($x=0;$x -lt 12;$x++){
          $sx=$x0+[Math]::Floor(($x+.5)*($x1-$x0+1)/12)
          $sy=$y0+[Math]::Floor(($y+.5)*($y1-$y0+1)/16)
          $atlas.Add($surface.GetPixel($sx,$sy).R)
       }}
       $paint.Dispose();$surface.Dispose()
    }
    $font.Dispose()
 }
}
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot '../src-tauri/src/digits.bin'),$atlas.ToArray())
