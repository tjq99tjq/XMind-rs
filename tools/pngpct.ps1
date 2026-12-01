param([string]$p)
Add-Type -AssemblyName System.Drawing
$bmp = [System.Drawing.Bitmap]::FromFile($p)
$w = $bmp.Width; $h = $bmp.Height
$step = [math]::Max(6, [int]([math]::Max($w, $h) / 900))
$non = 0; $tot = 0
for ($x = 0; $x -lt $w; $x += $step) {
    for ($y = 0; $y -lt $h; $y += $step) {
        $c = $bmp.GetPixel($x, $y); $tot++
        if (($c.R -lt 235) -or ($c.G -lt 235) -or ($c.B -lt 235)) { $non++ }
    }
}
$bmp.Dispose()
$pct = if ($tot -gt 0) { [math]::Round(100 * $non / $tot, 2) } else { 0 }
"  {0,-14} {1,5}x{2,-6} nonwhite={3}%  (步长{4}, 采样{5})" -f (Split-Path $p -Leaf), $w, $h, $pct, $step, $tot
