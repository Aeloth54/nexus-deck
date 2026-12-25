# Runs inside Windows Sandbox: hands and eyes for whoever tries Nexus there. It runs the files that
# box.mjs leaves in C:\box\in, one at a time, and answers in C:\box\out.
$ErrorActionPreference = 'Continue'
if (-not (Test-Path C:\Users\WDAGUtilityAccount)) { throw 'only for Windows Sandbox: it moves the mouse' }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Hand {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern short VkKeyScan(char c);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr p);
  delegate bool Each(IntPtr w, IntPtr p);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
  public static List<IntPtr> All() { var l = new List<IntPtr>(); EnumWindows((w, p) => { l.Add(w); return true; }, IntPtr.Zero); return l; }
}
'@
[void][Hand]::SetProcessDPIAware()
$codes = @{ win = 0x5B; ctrl = 0x11; alt = 0x12; shift = 0x10; enter = 0x0D; esc = 0x1B; tab = 9; space = 0x20; back = 8; del = 0x2E
  up = 0x26; down = 0x28; left = 0x25; right = 0x27; home = 0x24; end = 0x23; pgup = 0x21; pgdn = 0x22 }
function Wait-Ms([int]$ms) { Start-Sleep -Milliseconds $ms }
function Move-To([int]$x, [int]$y) { [void][Hand]::SetCursorPos($x - 2, $y); Wait-Ms 30; [void][Hand]::SetCursorPos($x, $y); [Hand]::mouse_event(1, 0, 0, 0, 0); Wait-Ms 60 }
function Press-Button([string]$b, [bool]$down) {
  $f = @{ left = 2, 4; right = 8, 16; middle = 32, 64 }[$b]
  [Hand]::mouse_event($(if ($down) { $f[0] } else { $f[1] }), 0, 0, 0, 0)
}
# Click-At 100 20 [left|right|middle] [times]
function Click-At([int]$x, [int]$y, [string]$b = 'left', [int]$n = 1) {
  Move-To $x $y; for ($i = 0; $i -lt $n; $i++) { Press-Button $b $true; Wait-Ms 40; Press-Button $b $false; Wait-Ms 60 }; Wait-Ms 350
}
function Drag-To([int]$x, [int]$y, [int]$x2, [int]$y2) {
  Move-To $x $y; Press-Button left $true; Wait-Ms 120
  for ($i = 1; $i -le 20; $i++) { [void][Hand]::SetCursorPos($x + ($x2 - $x) * $i / 20, $y + ($y2 - $y) * $i / 20); [Hand]::mouse_event(1, 0, 0, 0, 0); Wait-Ms 20 }
  Wait-Ms 150; Press-Button left $false; Wait-Ms 400
}
# Positive goes up.
function Roll-At([int]$x, [int]$y, [int]$steps) { Move-To $x $y; for ($i = 0; $i -lt [math]::Abs($steps); $i++) { [Hand]::mouse_event(0x800, 0, 0, 120 * [math]::Sign($steps), 0); Wait-Ms 40 }; Wait-Ms 300 }
# Send-Keys 'ctrl+shift+esc', 'win', 'a'
function Send-Keys([string]$keys) {
  $all = $keys.ToLower().Split('+') | ForEach-Object { if ($codes.ContainsKey($_)) { $codes[$_] } elseif ($_ -match '^f(\d+)$') { 0x6F + [int]$Matches[1] } else { [Hand]::VkKeyScan($_[0]) -band 0xFF } }
  $flag = { param($k) if ($k -in 0x5B, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2E) { 1 } else { 0 } }
  foreach ($k in $all) { [Hand]::keybd_event($k, 0, (& $flag $k), 0); Wait-Ms 30 }
  [array]::Reverse($all)
  foreach ($k in $all) { [Hand]::keybd_event($k, 0, (& $flag $k) + 2, 0); Wait-Ms 30 }
  Wait-Ms 350
}
function Type-Text([string]$text) { foreach ($c in $text.ToCharArray()) { [Windows.Forms.SendKeys]::SendWait($(if ('+^%~(){}[]'.Contains($c)) { "{$c}" } else { "$c" })); Wait-Ms 25 }; Wait-Ms 300 }
# Take-Shot name [x y w h]: C:\box\out\name.png
function Take-Shot([string]$name, [int]$x = 0, [int]$y = 0, [int]$w = 0, [int]$h = 0) {
  if (-not $w) { $s = [Windows.Forms.SystemInformation]::VirtualScreen; $x, $y, $w, $h = $s.X, $s.Y, $s.Width, $s.Height }
  $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size)
  $b.Save("C:\box\out\$name.png"); $g.Dispose(); $b.Dispose(); "shot $name ${w}x$h"
}
# Visible windows with a title, from the front to the back.
function Get-Windows {
  $front = [Hand]::GetForegroundWindow()
  foreach ($w in [Hand]::All()) {
    $t = New-Object Text.StringBuilder 200; [void][Hand]::GetWindowText($w, $t, 200)
    if (-not [Hand]::IsWindowVisible($w) -or ($t.Length -eq 0 -and $w -ne $front)) { continue }
    $r = New-Object Hand+Rect; [void][Hand]::GetWindowRect($w, [ref]$r); $q = 0; [void][Hand]::GetWindowThreadProcessId($w, [ref]$q)
    '{0}{1} [{2}] {3} {4},{5} {6}x{7}' -f $(if ($w -eq $front) { '* ' } else { '  ' }), $t, (Get-Process -Id $q -ErrorAction SilentlyContinue).Name, $(if ([Hand]::IsIconic($w)) { 'MINIMIZED' } else { 'open' }), $r.L, $r.T, ($r.R - $r.L), ($r.B - $r.T)
  }
}
# Without administrator rights, as a person would.
function Start-Normal([string]$path) { & explorer.exe $path; Wait-Ms 1500 }

# Locked, nobody could come back in.
$policy = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Policies\System'
New-Item -Force $policy | Out-Null; Set-ItemProperty $policy DisableLockWorkstation 1 -Type DWord
New-Item -ItemType Directory -Force C:\box\in, C:\box\out | Out-Null
'ready' | Set-Content C:\box\out\ready.txt
while ($true) {
  $next = Get-ChildItem C:\box\in\*.ps1 -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -First 1
  if (-not $next) { Start-Sleep -Milliseconds 100; continue }
  $code = Get-Content $next.FullName -Raw -Encoding UTF8; Remove-Item $next.FullName
  $said = try { . ([scriptblock]::Create($code)) 2>&1 | Out-String -Width 220 } catch { "ERROR $_" }
  [IO.File]::WriteAllText("C:\box\out\$($next.BaseName).tmp", "$said"); Move-Item "C:\box\out\$($next.BaseName).tmp" "C:\box\out\$($next.BaseName).txt"
}
