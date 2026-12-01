# Design parity check: the native window must look 1:1 like the web UI.
# Renders the web UI (mock data, headless Edge, no visible window) and the native UI
# (`yt-music-native --measure @mock`, headless) at a few window sizes, then writes
# web-*.png, native-*.png, diff-*.png (red = differs by more than 24/255) and prints the
# share of differing pixels. What remains after a good run is glyph edges: Chromium and
# Slint rasterize text differently.
# Usage (after `cargo build --release` in desktop/):
#   powershell -File desktop\tools\parity\compare.ps1 [-Out <dir>] [-Sizes 1440x900,1280x800,1000x700]
param([string]$Out = "$env:TEMP\yt-music-parity", [string]$Sizes = "1440x900,1280x800,1000x700")
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$repo = (Resolve-Path "$here\..\..\..").Path
$native = "$repo\desktop\target\release\yt-music-native.exe"
$edgeExe = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class PixDiff {
  static byte[] Px(Bitmap b) { var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb); var a = new byte[d.Stride * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a; }
  public static double Run(string web, string native, string outPath) {
    using (var a = new Bitmap(web)) using (var b = new Bitmap(native)) {
      var pa = Px(a); var pb = Px(b); var o = new byte[pa.Length]; long n = 0;
      for (int i = 0; i < pa.Length; i += 4) {
        int m = Math.Max(Math.Abs(pa[i] - pb[i]), Math.Max(Math.Abs(pa[i + 1] - pb[i + 1]), Math.Abs(pa[i + 2] - pb[i + 2])));
        if (m > 24) { n++; o[i] = 80; o[i + 1] = 40; o[i + 2] = 255; } else { o[i] = o[i + 1] = o[i + 2] = (byte)(pa[i + 2] / 4); }
        o[i + 3] = 255;
      }
      using (var d = new Bitmap(a.Width, a.Height, PixelFormat.Format32bppArgb)) { var bd = d.LockBits(new Rectangle(0, 0, d.Width, d.Height), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb); Marshal.Copy(o, 0, bd.Scan0, o.Length); d.UnlockBits(bd); d.Save(outPath); }
      return 100.0 * n / (pa.Length / 4);
    }
  }
}
"@
$srv = Start-Process node -ArgumentList "`"$here\serve.mjs`"", "`"$repo\ui`"" -PassThru -WindowStyle Hidden
try {
  foreach ($s in $Sizes.Split(",")) {
    $w, $h = $s.Split("x")
    $profile = "$Out\edge-profile"
    Start-Process $edgeExe -ArgumentList "--headless=new", "--remote-debugging-port=9333", "--user-data-dir=`"$profile`"", "--no-first-run", "--window-size=$w,$h", "about:blank" -WindowStyle Hidden | Out-Null
    Start-Sleep -Seconds 3
    node "$here\shot.mjs" 9333 "http://127.0.0.1:5181/#search" "$Out\web-$s.png" $w $h | Out-Null
    Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like "*$profile*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

    $env:YTUBEM_DATA_DIR = "$Out\data"
    Remove-Item "$Out\native.out" -ErrorAction SilentlyContinue
    $p = Start-Process $native -ArgumentList "--measure", "@mock", "`"$Out\native-$s.png`"", $s -PassThru -WindowStyle Hidden -RedirectStandardOutput "$Out\native.out"
    while (-not $p.HasExited -and -not (Select-String -Path "$Out\native.out" -Pattern READY -Quiet -ErrorAction SilentlyContinue)) { Start-Sleep -Milliseconds 200 }
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    "{0}: {1:N2}% of pixels differ" -f $s, [PixDiff]::Run("$Out\web-$s.png", "$Out\native-$s.png", "$Out\diff-$s.png")
  }
} finally {
  Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue
}
"images in $Out"
