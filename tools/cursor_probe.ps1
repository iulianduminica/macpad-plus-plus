# Read the OS cursor over a screen point.
#
# The user's report was that the tab strip's close box and "+" do not feel like
# buttons because the cursor never becomes a hand. That is only observable in the
# real window: egui asks for a cursor icon and eframe hands it to the OS. So this
# asks the OS what cursor it is actually showing, and compares the handle with the
# one Windows uses for the hand.
#
# Usage: powershell -File tools/cursor_probe.ps1 -Pid2 <pid> -Points "x,y|x,y"
# Points are in the window's client coordinates.
param(
    [Parameter(Mandatory = $true)][int]$Pid2,
    [Parameter(Mandatory = $true)][string]$Points,
    [int]$SettleMs = 300
)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -Namespace Win32 -Name Cur -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)]
public struct PT { public int X; public int Y; }
[StructLayout(LayoutKind.Sequential)]
public struct RECT { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential)]
public struct CURSORINFO { public uint cbSize; public int flags; public IntPtr hCursor; public PT ptScreenPos; }
[DllImport("user32.dll")] public static extern bool GetCursorInfo(out CURSORINFO pci);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
[DllImport("user32.dll")] public static extern IntPtr LoadCursor(IntPtr h, int lp);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref PT p);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
public static IntPtr Hand()  { return LoadCursor(IntPtr.Zero, 32649); } // IDC_HAND
public static IntPtr Arrow() { return LoadCursor(IntPtr.Zero, 32512); } // IDC_ARROW
public static IntPtr IBeam() { return LoadCursor(IntPtr.Zero, 32513); } // IDC_IBEAM
public static IntPtr Current() { var ci = new CURSORINFO(); ci.cbSize = (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(CURSORINFO)); GetCursorInfo(out ci); return ci.hCursor; }
'@

$hand = [Win32.Cur]::Hand()
$arrow = [Win32.Cur]::Arrow()
$ibeam = [Win32.Cur]::IBeam()
"hand=$hand arrow=$arrow ibeam=$ibeam"

$win = Get-Process -Id $Pid2 -ErrorAction SilentlyContinue
if (-not $win) { throw "no process $Pid2" }
$hwnd = $win.MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) { throw "no main window" }
$wr = New-Object Win32.Cur+RECT
[void][Win32.Cur]::GetWindowRect($hwnd, [ref]$wr)
$cr = New-Object Win32.Cur+RECT
[void][Win32.Cur]::GetClientRect($hwnd, [ref]$cr)
$o = New-Object Win32.Cur+PT
[void][Win32.Cur]::ClientToScreen($hwnd, [ref]$o)
"window: $($wr.Left),$($wr.Top) - $($wr.Right),$($wr.Bottom)   client: $($cr.Right)x$($cr.Bottom)  origin: $($o.X),$($o.Y)"

foreach ($spec in ($Points -split '\|')) {
    $xy = $spec.Split(',')
    $p = New-Object Win32.Cur+PT
    $p.X = [int]$xy[0]
    $p.Y = [int]$xy[1]
    [void][Win32.Cur]::ClientToScreen($hwnd, [ref]$p)
    [void][Win32.Cur]::SetCursorPos($p.X, $p.Y)
    Start-Sleep -Milliseconds $SettleMs
    $h = [Win32.Cur]::Current()
    $name = if ($h -eq $hand) { 'HAND' } elseif ($h -eq $arrow) { 'arrow' } elseif ($h -eq $ibeam) { 'ibeam' } else { "other:$h" }
    "  client $($xy[0]),$($xy[1]) -> screen $($p.X),$($p.Y) : $name"
}
