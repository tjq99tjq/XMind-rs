$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Drawing;
using System.Drawing.Imaging;
public class WinCap {
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr hdcBlt, int nFlags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    public static string Shot(IntPtr hwnd, string path) {
        RECT r;
        GetWindowRect(hwnd, out r);
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        if (w <= 0 || h <= 0) return "bad_rect:" + w + "x" + h;
        using (Bitmap bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb)) {
            using (Graphics g = Graphics.FromImage(bmp)) {
                IntPtr hdc = g.GetHdc();
                PrintWindow(hwnd, hdc, 2);
                g.ReleaseHdc(hdc);
            }
            bmp.Save(path, ImageFormat.Png);
        }
        return w + "x" + h;
    }
}
"@ -ReferencedAssemblies System.Drawing
$procName = if ($args.Count -gt 1) { $args[1] } else { 'thinoda' }
$proc = Get-Process -Name $procName -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $proc) { throw "no $procName window" }
"hwnd=$($proc.MainWindowHandle) title='$($proc.MainWindowTitle)' mem=$([int]($proc.WorkingSet64/1MB))MB"
$out = $args[0]
$res = [WinCap]::Shot($proc.MainWindowHandle, $out)
"shot=$res file=$out"

# 画布区域非白像素占比（自动判定是否白屏）
$bmp = [System.Drawing.Bitmap]::FromFile($out)
$w = $bmp.Width; $h = $bmp.Height
$x0 = [int]($w * 0.20); $x1 = [int]($w * 0.78)
$y0 = [int]($h * 0.10); $y1 = [int]($h * 0.95)
$nonWhite = 0; $total = 0
for ($x = $x0; $x -lt $x1; $x += 6) {
    for ($y = $y0; $y -lt $y1; $y += 6) {
        $c = $bmp.GetPixel($x, $y)
        $total++
        if (($c.R -lt 235) -or ($c.G -lt 235) -or ($c.B -lt 235) -or ($c.A -lt 200)) { $nonWhite++ }
    }
}
$bmp.Dispose()
$pct = if ($total -gt 0) { [math]::Round(100 * $nonWhite / $total, 3) } else { 0 }
"canvas_nonwhite_pct=$pct  (画布区域 $($x1-$x0)x$($y1-$y0), 采样 $total 点)"
