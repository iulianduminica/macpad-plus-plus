# MacPad++ — drive the already-running instance and capture the window.
#
#   .\tools\drive.ps1 -ClickAt '211,43|240,108' -Keys '^s'
#
# Coordinates are window-relative pixels, so menu items and dialog fields can be
# clicked by position. shot.ps1 launches a fresh process; this one attaches to
# the running one, which is what multi-step flows (convert, save, convert again)
# need.
#
# Two traps, both learned the hard way:
#   - SendKeys reads ( ) + ^ % ~ as its own syntax. A regex typed as a literal
#     pattern must be escaped: "(\w+) (\w+)" is sent as {(}\w{+}{)} {(}\w{+}{)}.
#   - Panel layouts shift under you. The Find/Replace history combo appears
#     after the first search and widens the panel, and the regex hint row moves
#     the buttons down. Measure from a screenshot of the state you are about to
#     drive; a stale coordinate can land in the editor, where Ctrl+A and Delete
#     wipe the buffer.
param(
    [string]$Keys = "",
    [string]$ClickAt = "",
    # "x,y" pairs clicked twice inside the double-click window. Two separate
    # ClickAt entries are ~500 ms apart, which is too slow to register.
    [string]$DoubleClick = "",
    # "x,y" pairs clicked three times inside the double-click window.
    [string]$TripleClick = "",
    # "x,y,N" - click N times at the position, 90 ms apart.
    [string]$ClickSeq = "",
    [string]$Out = "drive.png",
    [int]$TypeDelayMs = 300,
    [int]$PostMs = 700
)

$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Win32 -Name Drive -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, int e);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
[DllImport("user32.dll")] public static extern IntPtr SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }

/// Raise a window above the rest. SetForegroundWindow alone is refused when
/// another process holds the foreground, and then the clicks land on that other
/// window - which looks like a broken app. Topmost then not-topmost forces it
/// forward without the foreground lock, and SW_RESTORE undoes a minimisation.
public static void Raise(IntPtr h) {
  ShowWindow(h, 9);                                  // SW_RESTORE
  SetWindowPos(h, (IntPtr)(-1), 0, 0, 0, 0, 0x0040 | 0x0001 | 0x0002); // TOPMOST, SHOWWINDOW, NOSIZE
  SetWindowPos(h, (IntPtr)(-2), 0, 0, 0, 0, 0x0040 | 0x0001 | 0x0002); // NOTOPMOST
  SetForegroundWindow(h);
  BringWindowToTop(h);
}
[DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr l);
public delegate bool EnumWindowsProc(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);

/// The process's main editing window: the largest visible top-level window it
/// owns. $proc.MainWindowHandle is a heuristic that picks a small helper window
/// (a tooltip, a drag helper) as soon as the app has more than one, and then
/// every click lands on a 16x16 rectangle.
public static IntPtr LargestWindow(uint pid) {
  IntPtr best = IntPtr.Zero; long bestArea = 0;
  EnumWindows((h, l) => {
    uint p; GetWindowThreadProcessId(h, out p);
    if (p != pid || !IsWindowVisible(h)) return true;
    RECT r; if (!GetWindowRect(h, out r)) return true;
    long area = (long)(r.R - r.L) * (r.B - r.T);
    if (area > bestArea) { bestArea = area; best = h; }
    return true;
  }, IntPtr.Zero);
  return best;
}
[DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
'@ | Out-Null

$proc = Get-Process macpad -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { throw "no running macpad process; use shot.ps1 to launch one" }

$rect = New-Object Win32.Drive+RECT
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 50; $i++) {
    $proc.Refresh()
    $hwnd = [Win32.Drive]::LargestWindow([uint32]$proc.Id)
    if ($hwnd -ne [IntPtr]::Zero) {
        [Win32.Drive]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
        if (($rect.R - $rect.L) -gt 200) { break }
    }
    Start-Sleep -Milliseconds 200
}
if ($hwnd -eq [IntPtr]::Zero) { throw "no visible window for pid $($proc.Id)" }
$w = $rect.R - $rect.L
$h = $rect.B - $rect.T

function Click-At([int]$x, [int]$y) {
    [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::mouse_event(0x02, 0, 0, 0, 0)   # left down
    Start-Sleep -Milliseconds 80
    [Win32.Drive]::mouse_event(0x04, 0, 0, 0, 0)   # left up
    Start-Sleep -Milliseconds 250
}

[Win32.Drive]::Raise($hwnd)
Start-Sleep -Milliseconds 400

foreach ($pair in $ClickAt.Split("|")) {
    if (-not $pair.Trim()) { continue }
    $xy = $pair.Split(",")
    Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
}

function Double-Click-At([int]$x, [int]$y) {
    [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::mouse_event(0x02, 0, 0, 0, 0)   # down
    Start-Sleep -Milliseconds 55
    [Win32.Drive]::mouse_event(0x04, 0, 0, 0, 0)   # up
    Start-Sleep -Milliseconds 55
    [Win32.Drive]::mouse_event(0x02, 0, 0, 0, 0)   # down again, inside 450 ms
    Start-Sleep -Milliseconds 55
    [Win32.Drive]::mouse_event(0x04, 0, 0, 0, 0)   # up
    Start-Sleep -Milliseconds 250
}

function Click-Sequence([int]$x, [int]$y, [int]$times, [int]$gap = 45) {
    [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    for ($n = 0; $n -lt $times; $n++) {
        [Win32.Drive]::mouse_event(0x02, 0, 0, 0, 0)   # down
        Start-Sleep -Milliseconds $gap
        [Win32.Drive]::mouse_event(0x04, 0, 0, 0, 0)   # up
        Start-Sleep -Milliseconds $gap
    }
    Start-Sleep -Milliseconds 250
}

foreach ($spec in $ClickSeq.Split("|")) {
    if (-not $spec.Trim()) { continue }
    $xy = $spec.Split(",")
    $gap = if ($xy.Count -ge 4) { [int]$xy[3].Trim() } else { 45 }
    Click-Sequence ([int]$xy[0].Trim()) ([int]$xy[1].Trim()) ([int]$xy[2].Trim()) $gap
}

foreach ($pair in $TripleClick.Split("|")) {
    if (-not $pair.Trim()) { continue }
    $xy = $pair.Split(",")
    Click-Sequence ([int]$xy[0].Trim()) ([int]$xy[1].Trim()) 3
}

foreach ($pair in $DoubleClick.Split("|")) {
    if (-not $pair.Trim()) { continue }
    $xy = $pair.Split(",")
    Click-Sequence ([int]$xy[0].Trim()) ([int]$xy[1].Trim()) 2
}

if ($Keys) {
    foreach ($entry in $Keys.Split("|")) {
        if (-not $entry.Trim()) { continue }
        if ($entry.StartsWith("@")) {
            $xy = $entry.Substring(1).Split(",")
            Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
        } else {
            [System.Windows.Forms.SendKeys]::SendWait($entry)
            Start-Sleep -Milliseconds $TypeDelayMs
        }
    }
}

Start-Sleep -Milliseconds $PostMs

$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.L, $rect.T, 0, 0, $bmp.Size)
$path = Join-Path $PSScriptRoot $Out
$bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()

$proc.Refresh()
$sb = New-Object Text.StringBuilder 512
[void][Win32.Drive]::GetWindowText($hwnd, $sb, 512)
Write-Output "title:  $($sb.ToString())"
Write-Output "window: ${w}x${h} at $($rect.L),$($rect.T)"
Write-Output "shot:   $path"
