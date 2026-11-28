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
    # "x,y,notches" — notches is the wheel amount, negative scrolls down. Used to
    # reach the items at the foot of a long menu.
    [string]$WheelAt = "",
    [string]$ClickAt = "",
    # "x,y" pairs clicked twice inside the double-click window. Two separate
    # ClickAt entries are ~500 ms apart, which is too slow to register.
    [string]$DoubleClick = "",
    # "x,y" pairs clicked with Ctrl held: Notepad++'s "Ctrl+Click to open URL",
    # and the editor's add-a-caret gesture.
    [string]$CtrlClickAt = "",
    # "x,y" pairs clicked with the right button: the editor's context menu.
    [string]$RightClickAt = "",
    # "x,y" pairs clicked three times inside the double-click window.
    [string]$TripleClick = "",
    # "x,y,N" - click N times at the position, 90 ms apart.
    [string]$ClickSeq = "",
    # "x1,y1,x2,y2" - Alt+drag from the first point to the second: the editor's
    # rectangular (column) selection. The pointer moves in steps with the button
    # held, which is what a drag is; a jump straight to the end is not.
    [string]$AltDrag = "",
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
  // SetForegroundWindow and BringWindowToTop are deliberately NOT called here.
  // They send to, or wait on, the target's message queue: for a window the OS
  // reports as not responding (which an eframe/GL window does even while it
  // paints fine), BringWindowToTop blocks for minutes. TOPMOST is enough - the
  // harness clicks by screen position, and the topmost window is what is there.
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
  // The callback runs inside native code, so an inline lambda can be garbage
  // collected while the enumeration is in flight - which hangs the caller. The
  // delegate is created once and kept in a static field, and the state it
  // accumulates lives in statics too.
  if (_cb == null) _cb = Cb;
  _pid = pid; _best = IntPtr.Zero; _bestArea = 0;
  EnumWindows(_cb, IntPtr.Zero);
  return _best;
}
static EnumWindowsProc _cb;
static uint _pid;
static IntPtr _best;
static long _bestArea;
static bool Cb(IntPtr h, IntPtr l) {
  uint p; GetWindowThreadProcessId(h, out p);
  if (p != _pid || !IsWindowVisible(h)) return true;
  RECT r; if (!GetWindowRect(h, out r)) return true;
  long area = (long)(r.R - r.L) * (r.B - r.T);
  if (area > _bestArea) { _bestArea = area; _best = h; }
  return true;
}
[DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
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

# Right button: MOUSEEVENTF_RIGHTDOWN 0x08, RIGHTUP 0x10. This is how the
# editor's context menu is driven.
function Right-Click-At([int]$x, [int]$y) {
    # The pointer has to be *seen* at the target before the button goes down.
    # egui reports the click position from pointer motion, and a warp-and-click
    # in one step gives it a click with no position at all - which is why a
    # right-click on a tab never reached the app. Two steps, with a pause, so
    # the motion lands in an earlier frame than the press.
    [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 250
    [Win32.Drive]::SetCursorPos($rect.L + $x + 1, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::mouse_event(0x08, 0, 0, 0, 0)   # right down
    Start-Sleep -Milliseconds 80
    [Win32.Drive]::mouse_event(0x10, 0, 0, 0, 0)   # right up
    Start-Sleep -Milliseconds 250
}

[Win32.Drive]::Raise($hwnd)
Start-Sleep -Milliseconds 400

foreach ($pair in $ClickAt.Split("|")) {
    if (-not $pair.Trim()) { continue }
    $xy = $pair.Split(",")
    Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
}

foreach ($pair in $RightClickAt.Split("|")) {
    if (-not $pair.Trim()) { continue }
    $xy = $pair.Split(",")
    Right-Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
}

foreach ($pair in $CtrlClickAt.Split("|")) {
    if (-not $pair.Trim()) { continue }
    $xy = $pair.Split(",")
    # Ctrl down, click, Ctrl up. The modifier has to be held across the click,
    # so the editor sees a Ctrl+click and not a click plus a key.
    [Win32.Drive]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)       # Ctrl down
    Start-Sleep -Milliseconds 120
    Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)       # Ctrl up
    Start-Sleep -Milliseconds 200
}

function Wheel-At([int]$x, [int]$y, [int]$notches) {
    # MOUSEEVENTF_WHEEL is 0x0800; the delta is in wheel notches, and one notch
    # is WHEEL_DELTA = 120. Scrolling down is negative.
    [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    for ($n = 0; $n -lt [Math]::Abs($notches); $n++) {
        # mouse_event's delta is declared UInt32. Windows PowerShell cannot cast a
        # negative number to UInt32, so a down-notch is passed as the unsigned
        # value whose bit pattern is -120: 2^32 - 120.
        $delta = if ($notches -lt 0) { [uint32]4294967176 } else { [uint32]120 }
        [Win32.Drive]::mouse_event(0x0800, 0, 0, $delta, 0) | Out-Null
        Start-Sleep -Milliseconds 90
    }
    Start-Sleep -Milliseconds 200
}

# Runs after the function definitions above, so the helpers are in scope.
foreach ($triple in $WheelAt.Split("|")) {
    if (-not $triple.Trim()) { continue }
    $xyz = $triple.Split(",")
    Wheel-At ([int]$xyz[0].Trim()) ([int]$xyz[1].Trim()) ([int]$xyz[2].Trim())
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

function Alt-Drag([int]$x1, [int]$y1, [int]$x2, [int]$y2) {
    # Alt held, button down at the start, pointer stepped to the end, button up.
    # Stepping matters: the widget extends the block on PointerMoved, so a
    # single jump would leave a zero-width block.
    [Win32.Drive]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)          # Alt down
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::SetCursorPos($rect.L + $x1, $rect.T + $y1) | Out-Null
    Start-Sleep -Milliseconds 150
    [Win32.Drive]::mouse_event(0x02, 0, 0, 0, 0)                     # left down
    $steps = 14
    for ($i = 1; $i -le $steps; $i++) {
        $x = $x1 + [int](($x2 - $x1) * $i / $steps)
        $y = $y1 + [int](($y2 - $y1) * $i / $steps)
        [Win32.Drive]::SetCursorPos($rect.L + $x, $rect.T + $y) | Out-Null
        Start-Sleep -Milliseconds 35
    }
    [Win32.Drive]::SetCursorPos($rect.L + $x2, $rect.T + $y2) | Out-Null
    Start-Sleep -Milliseconds 120
    [Win32.Drive]::mouse_event(0x04, 0, 0, 0, 0)                     # left up
    Start-Sleep -Milliseconds 150
    [Win32.Drive]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)          # Alt up
    Start-Sleep -Milliseconds 200
}

foreach ($spec in $AltDrag.Split("|")) {
    if (-not $spec.Trim()) { continue }
    $xy = $spec.Split(",")
    Alt-Drag ([int]$xy[0].Trim()) ([int]$xy[1].Trim()) ([int]$xy[2].Trim()) ([int]$xy[3].Trim())
}

if ($Keys) {
    foreach ($entry in $Keys.Split("|")) {
        if (-not $entry.Trim()) { continue }
        if ($entry.StartsWith("@")) {
            $xy = $entry.Substring(1).Split(",")
            Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
        } else {
            # SendWait, not Send: Send requires the CALLING process to pump Windows
        # messages, and a console PowerShell does not, so it throws.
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
