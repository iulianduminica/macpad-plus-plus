# Capture a window's rectangle without touching the foreground, to tell an
# unresponsive app apart from a harness that blocks in SetForegroundWindow.
param([int]$Pid2 = 0, [string]$Out = 'probe.png')
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$sig = @'
using System;
using System.Runtime.InteropServices;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr l);
  public delegate bool EnumWindowsProc(IntPtr h, IntPtr l);
  [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  static EnumWindowsProc _cb; static uint _pid; static IntPtr _best; static long _area;
  static bool Cb(IntPtr h, IntPtr l) {
    uint p; GetWindowThreadProcessId(h, out p);
    if (p != _pid || !IsWindowVisible(h)) return true;
    RECT r; if (!GetWindowRect(h, out r)) return true;
    long a = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
    if (a > _area) { _area = a; _best = h; }
    return true;
  }
  public static IntPtr Largest(uint pid) {
    if (_cb == null) _cb = Cb;
    _pid = pid; _best = IntPtr.Zero; _area = 0;
    EnumWindows(_cb, IntPtr.Zero);
    return _best;
  }
}
'@
Add-Type -TypeDefinition $sig

$p = Get-Process -Id $Pid2
$hwnd = [P]::Largest([uint32]$p.Id)
"largest hwnd: $hwnd"
if (-not $hwnd) { throw 'no window' }
$rect = New-Object P+RECT
if (-not [P]::GetWindowRect($hwnd, [ref]$rect)) { throw 'GetWindowRect failed' }
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
"rect: ${w}x${h} at $($rect.Left),$($rect.Top)"
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $w, $h))
$path = Join-Path (Get-Location) $Out
$bmp.Save($path)
$g.Dispose(); $bmp.Dispose()
"saved: $path"
"responding: $($p.Responding)  cpu: $([math]::Round($p.TotalProcessorTime.TotalSeconds,2))"
