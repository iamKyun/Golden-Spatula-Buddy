#requires -Version 7.0
# Synthetic overlays only. The board underneath comes from the existing offline suite.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$work=Join-Path $PSScriptRoot '../.work'
$background=Join-Path $work 'full-sim.png'
if(!(Test-Path -LiteralPath $background)){throw 'Prepare .work/full-sim.png with tools/game-2k.cjs first.'}
function New-BuddyTaskFixture([string]$Name,[int]$Left,[int]$Top,[string[]]$Rows,[int]$Width=2560,[string]$Heading='解锁任务') {
    $bitmap=[Drawing.Bitmap]::new($background)
    $g=[Drawing.Graphics]::FromImage($bitmap)
    $g.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $title=[Drawing.Font]::new('Microsoft YaHei UI',34,[Drawing.FontStyle]::Bold,[Drawing.GraphicsUnit]::Pixel)
    $font=[Drawing.Font]::new('Microsoft YaHei UI',30,[Drawing.FontStyle]::Regular,[Drawing.GraphicsUnit]::Pixel)
    $bg=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(16,35,53))
    $gold=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255,219,149))
    $pen=[Drawing.Pen]::new($gold,2)
    try {
        $height=$Rows.Length*72+110
        $g.FillRectangle($bg,$Left,$Top,590,$height)
        $g.DrawRectangle($pen,$Left,$Top,590,$height)
        $g.DrawString($Heading,$title,$gold,($Left+27),($Top+16))
        for($i=0;$i -lt $Rows.Length;$i++){
            $parts=$Rows[$i].Split('|')
            $y=$Top+92+72*$i
            $g.DrawString($parts[0],$font,[Drawing.Brushes]::White,($Left+32),$y)
            if($parts.Count -gt 1){$g.DrawString($parts[1],$font,$gold,($Left+360),$y)}
        }
        $out=[Drawing.Bitmap]::new($bitmap,$Width,([int]($Width*9/16)))
        try{$out.Save((Join-Path $work "task-$Name.png"),[Drawing.Imaging.ImageFormat]::Png)}
        finally{$out.Dispose()}
    }finally{
        foreach($r in @($pen,$bg,$gold,$font,$title,$g,$bitmap)){$r.Dispose()}
    }
}
New-BuddyTaskFixture 'right' 1840 285 @('凯尔|3/4','娑娜|12/15','提莫|728/900')
New-BuddyTaskFixture 'left' 95 220 @('凯尔|已解锁','金克丝|2/3','派克|78/85')
New-BuddyTaskFixture 'center' 910 330 @('凯尔|4/4','娑娜|已解锁','提莫|800/900')
New-BuddyTaskFixture 'noise' 1840 285 @('凯尔|尚未解锁','娑娜|12/60','金币|42/50')
New-BuddyTaskFixture 'small' 1180 290 @('凯尔|3/4','娑娜|8/15','提莫|540/900') 1920
New-BuddyTaskFixture 'covered' 910 330 @('凯尔|未完成','娑娜|12/60','提莫')
New-BuddyTaskFixture 'changed' 1840 285 @('凯尔|4/4','娑娜|13/15','提莫|728/900')

New-BuddyTaskFixture 'scout' 66 9 @() 2560 '返回我的棋盘'
New-BuddyTaskFixture 'draft' 66 9 @() 2560 '选秀阶段'
New-BuddyTaskFixture 'placement' 66 9 @() 2560 '本局排名 第3名'
New-BuddyTaskFixture 'augment' 164 185 @('飞升') 2560 '已选强化'
