# MacPad++ — capture the editor window for visual verification.
#
#   .\tools\shot.ps1                       # launch the debug build, shoot it
#   .\tools\shot.ps1 -Release              # use the release build
#   .\tools\shot.ps1 -File ..\README.md    # open a file, then shoot
#
# Writes shot.png next to the script and prints the window title.
param(
    [string]$Exe = "",
    [switch]$Release,
    [string]$File = "",
    [string]$Out = "shot.png",
    [int]$WaitMs = 4000,
    # Keystrokes to send to the window before capturing (SendKeys syntax).
    # Separate entries with "|", e.g. "hello|{ENTER}|world".
    [string]$Keys = "",
    # Clicks at window-relative pixel positions, "x,y" separated by "|".
    [string]$ClickAt = "",
    [int]$TypeDelayMs = 300,
    # Extra settle time after the last key, for work that runs on a worker
    # thread (a find-in-files scan) and finishes after the keys are in.
    [int]$PostMs = 500
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Exe) {
    $cfg = if ($Release) { "release" } else { "debug" }
    $Exe = Join-Path $root "target\$cfg\macpad.exe"
}
if (-not (Test-Path $Exe)) { throw "not built: $Exe" }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Win32 -Name Cap -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
[DllImport("user32.dll")] public static extern IntPtr SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr l);
public delegate bool EnumWindowsProc(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

/// The process's main editing window: its largest visible top-level window.
/// $proc.MainWindowHandle is a heuristic, and for this app it can return the
/// tray icon's hidden window - whose thread does not pump messages, so
/// SetWindowPos on it blocks for minutes. The callback is kept in a static
/// field because an inline lambda can be collected mid-enumeration.
static EnumWindowsProc _cb; static uint _pid; static IntPtr _best; static long _area;
static bool Cb(IntPtr h, IntPtr l) {
  uint p; GetWindowThreadProcessId(h, out p);
  if (p != _pid || !IsWindowVisible(h)) return true;
  RECT r; if (!GetWindowRect(h, out r)) return true;
  long a = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
  if (a > _area) { _area = a; _best = h; }
  return true;
}
public static IntPtr LargestWindow(uint pid) {
  if (_cb == null) _cb = Cb;
  _pid = pid; _best = IntPtr.Zero; _area = 0;
  EnumWindows(_cb, IntPtr.Zero);
  return _best;
}

/// Raise the window above everything. SetForegroundWindow alone is refused while
/// another process holds the foreground, and then clicks land on that window -
/// which reads as a broken app. Topmost then not-topmost forces it forward.
public static void Raise(IntPtr h) {
  ShowWindow(h, 9);
  SetWindowPos(h, (IntPtr)(-1), 0, 0, 0, 0, 0x0040 | 0x0001 | 0x0002);
  SetWindowPos(h, (IntPtr)(-2), 0, 0, 0, 0, 0x0040 | 0x0001 | 0x0002);
  // SetForegroundWindow and BringWindowToTop are deliberately NOT called here.
  // They send to, or wait on, the target's message queue: for a window the OS
  // reports as not responding (which an eframe/GL window does even while it
  // paints fine), BringWindowToTop blocks for minutes. TOPMOST is enough - the
  // harness clicks by screen position, and the topmost window is what is there.
}
'@ | Out-Null

$launch = @{ FilePath = $Exe; PassThru = $true }
if ($File) { $launch.ArgumentList = @($File) }
$proc = Start-Process @launch
Start-Sleep -Milliseconds $WaitMs

if ($proc.HasExited) { throw "macpad exited with code $($proc.ExitCode)" }
$proc.Refresh()

# Poll for the real editing window. MainWindowHandle is a heuristic that can
# hand back the tray icon's hidden window, whose thread does not pump messages -
# raising that blocks for minutes. So: enumerate the process's visible windows,
# take the largest, and only accept one that is big enough to be the editor.
$hwnd = [IntPtr]::Zero
$rect = New-Object Win32.Cap+RECT
$deadline = (Get-Date).AddSeconds(15)
while ((Get-Date) -lt $deadline) {
    $h = [Win32.Cap]::LargestWindow([uint32]$proc.Id)
    if ($h) {
        $r = New-Object Win32.Cap+RECT
        if ([Win32.Cap]::GetWindowRect($h, [ref]$r) -and ($r.Right - $r.Left) -gt 200) {
            $hwnd = $h
            $rect = $r
            break
        }
    }
    Start-Sleep -Milliseconds 400
}
if (-not $hwnd) { throw "no editing window for pid $($proc.Id) after 15s" }

[Win32.Cap]::Raise($hwnd)
Start-Sleep -Milliseconds 800
if (-not [Win32.Cap]::GetWindowRect($hwnd, [ref]$rect)) { throw "GetWindowRect failed" }
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
if ($w -lt 10 -or $h -lt 10) { throw "window is $w x $h" }

function Click-At([int]$x, [int]$y) {
    [Win32.Cap]::SetCursorPos($rect.Left + $x, $rect.Top + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    [Win32.Cap]::mouse_event(0x02, 0, 0, 0, [UIntPtr]::Zero)   # left button down
    [Win32.Cap]::mouse_event(0x04, 0, 0, 0, [UIntPtr]::Zero)   # left button up
    Start-Sleep -Milliseconds 250
}

if ($Keys) {
    # Click in the text area so the editor widget definitely has focus.
    Click-At ([int]($w / 2)) 200
    foreach ($entry in $Keys.Split("|")) {
        if ($entry.StartsWith("@")) {
            # "@x,y" clicks inside the window, so dialogs can be driven too.
            $xy = $entry.Substring(1).Split(",")
            Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
        } else {
            # SendWait, not Send: Send requires the CALLING process to pump Windows
    # messages, and a console PowerShell does not, so it throws.
    [System.Windows.Forms.SendKeys]::SendWait($entry)
            Start-Sleep -Milliseconds $TypeDelayMs
        }
    }
    Start-Sleep -Milliseconds $PostMs
}

if ($ClickAt) {
    foreach ($pair in $ClickAt.Split("|")) {
        $xy = $pair.Split(",")
        Click-At ([int]$xy[0].Trim()) ([int]$xy[1].Trim())
    }
    Start-Sleep -Milliseconds 500
}

$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $bmp.Size)
$path = Join-Path $PSScriptRoot $Out
$bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()

$proc.Refresh()
Write-Output "title:  $($proc.MainWindowTitle)"
Write-Output "window: ${w}x${h} at $($rect.Left),$($rect.Top)"
Write-Output "shot:   $path"
Write-Output "pid:    $($proc.Id)"
