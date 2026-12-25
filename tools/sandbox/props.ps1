# Things to try the bar with: two windows of one app, one of another, an icon next to the clock.
param([string]$name = 'Alpha', [int]$windows = 1, [switch]$tray)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$log = "C:\box\out\$name.log"
$all = for ($i = 1; $i -le $windows; $i++) {
  $f = New-Object Windows.Forms.Form; $f.Text = "$name $i"; $f.StartPosition = 'Manual'; $f.SetBounds(200 + 90 * $i, 150 + 70 * $i, 520, 340)
  $f.Controls.Add((New-Object Windows.Forms.TextBox -Property @{ Dock = 'Fill'; Multiline = $true })); $f.Show(); $f
}
if ($tray) {
  $n = New-Object Windows.Forms.NotifyIcon; $n.Icon = [Drawing.SystemIcons]::Shield; $n.Text = "$name icon"; $n.Visible = $true
  $m = New-Object Windows.Forms.ContextMenuStrip; [void]$m.Items.Add('First', $null, { Add-Content $log 'menu First' }); [void]$m.Items.Add('Second', $null, { Add-Content $log 'menu Second' }); $n.ContextMenuStrip = $m
  $n.Add_MouseClick({ Add-Content $log "click $($_.Button)" }); $n.Add_MouseDoubleClick({ Add-Content $log "double $($_.Button)" })
}
[Windows.Forms.Application]::Run()
