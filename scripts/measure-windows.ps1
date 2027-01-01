# Measure startup time and resident memory of the Windows build (repeatable).
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-windows.ps1 `
#       -Exe "D:\CODE\gongwei-kongxi\src-tauri\target\release\gongwei-kongxi.exe" -Runs 5 -SettleSeconds 8
#
# Definitions:
#   - WindowMs  = time from CreateProcess until the main window handle exists with a title.
#   - UiReadyMs = time from process start until the frontend reports ui_ready (profile loaded +
#                 PixiJS canvas mounted), logged by the app itself when GWS_STARTUP_LOG is set.
#   - Memory    = app process + all descendant processes (WebView2 browser/gpu/renderer/utility),
#                 measured SettleSeconds after the window appeared. PrivateMB is the primary
#                 number; WorkingSetMB sum double-counts shared pages and is informational only.
# ASCII-only output on purpose (Windows PowerShell 5.1 reads BOM-less scripts as ANSI).

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Runs = 5,
  [int]$SettleSeconds = 8
)

if (-not (Test-Path $Exe)) { Write-Error "Executable not found: $Exe"; exit 2 }
$Exe = (Resolve-Path $Exe).Path

function Get-DescendantProcesses([int]$RootPid) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
  $seen = @{}
  $result = @()
  $queue = New-Object System.Collections.Generic.Queue[int]
  $queue.Enqueue($RootPid)
  while ($queue.Count -gt 0) {
    $cur = $queue.Dequeue()
    foreach ($p in $all) {
      if ($p.ParentProcessId -eq $cur -and $p.ProcessId -ne $RootPid -and -not $seen.ContainsKey([int]$p.ProcessId)) {
        $seen[[int]$p.ProcessId] = $true
        $result += $p
        $queue.Enqueue([int]$p.ProcessId)
      }
    }
  }
  return $result
}

function Measure-Tree([int]$AppPid) {
  $items = @()
  $app = Get-Process -Id $AppPid -ErrorAction SilentlyContinue
  if ($app) {
    $items += [pscustomobject]@{ Name = 'gongwei-kongxi'; Pid = $app.Id; WsMB = [math]::Round($app.WorkingSet64 / 1MB, 1); PrivMB = [math]::Round($app.PrivateMemorySize64 / 1MB, 1) }
  }
  foreach ($d in (Get-DescendantProcesses $AppPid)) {
    $gp = Get-Process -Id $d.ProcessId -ErrorAction SilentlyContinue
    if ($gp) {
      $items += [pscustomobject]@{ Name = "$($d.Name)"; Pid = $gp.Id; WsMB = [math]::Round($gp.WorkingSet64 / 1MB, 1); PrivMB = [math]::Round($gp.PrivateMemorySize64 / 1MB, 1) }
    }
  }
  $ws = ($items | Measure-Object -Property WsMB -Sum).Sum
  $pv = ($items | Measure-Object -Property PrivMB -Sum).Sum
  $appPriv = 0.0; $wvPriv = 0.0
  foreach ($it in $items) { if ($it.Name -eq 'gongwei-kongxi') { $appPriv += $it.PrivMB } else { $wvPriv += $it.PrivMB } }
  return [pscustomobject]@{
    Items = $items
    TotalWsMB = [math]::Round($ws, 1)
    TotalPrivMB = [math]::Round($pv, 1)
    AppPrivMB = [math]::Round($appPriv, 1)
    WebViewPrivMB = [math]::Round($wvPriv, 1)
    Count = $items.Count
  }
}

function Remove-Log([string]$Path) {
  # Plain .NET delete: avoids shell wrappers around Remove-Item and never fails on missing files.
  try { if ([System.IO.File]::Exists($Path)) { [System.IO.File]::Delete($Path) } } catch { }
}

$results = @()
for ($i = 1; $i -le $Runs; $i++) {
  $log = Join-Path $env:TEMP ("gws-startup-{0}.log" -f $PID)
  Remove-Log $log
  $env:GWS_STARTUP_LOG = $log

  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $proc = Start-Process -FilePath $Exe -PassThru
  $deadline = (Get-Date).AddSeconds(25)
  $windowMs = $null
  $title = ''
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 30
    $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    if (-not $p) { break }
    if ($p.MainWindowHandle -ne 0 -and $p.MainWindowTitle) {
      $windowMs = [int]$sw.ElapsedMilliseconds
      $title = $p.MainWindowTitle
      break
    }
  }

  # wait for the frontend's ui_ready line (max 15s) without blocking the memory settle too long
  $uiMs = $null
  $uiDeadline = (Get-Date).AddSeconds(15)
  while ((Get-Date) -lt $uiDeadline) {
    if (Test-Path $log) {
      $line = Get-Content $log -ErrorAction SilentlyContinue | Select-Object -Last 1
      if ($line -match '^\d+$') { $uiMs = [int]$line; break }
    }
    Start-Sleep -Milliseconds 50
  }

  Start-Sleep -Seconds $SettleSeconds
  $mem = Measure-Tree $proc.Id
  $p2 = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
  $responding = if ($p2) { $p2.Responding } else { $false }

  $results += [pscustomobject]@{
    Run          = $i
    WindowMs     = $windowMs
    UiReadyMs    = $uiMs
    Title        = $title
    Responding   = $responding
    TotalPrivMB  = $mem.TotalPrivMB
    AppPrivMB    = $mem.AppPrivMB
    WebViewPrivMB = $mem.WebViewPrivMB
    TotalWsMB    = $mem.TotalWsMB
    Processes    = $mem.Count
    Detail       = (($mem.Items | ForEach-Object { "$($_.Name -replace '\.exe$','')#$($_.Pid) priv=$($_.PrivMB)" }) -join ' | ')
  }

  try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch { }
  Start-Sleep -Milliseconds 900
  foreach ($d in (Get-DescendantProcesses $proc.Id)) {
    Stop-Process -Id $d.ProcessId -Force -ErrorAction SilentlyContinue
  }
  Start-Sleep -Milliseconds 600
  Remove-Log $log
  Start-Sleep -Milliseconds 600
}
$env:GWS_STARTUP_LOG = $null

$results | Format-List

$win = @($results | Where-Object { $_.WindowMs -ne $null } | ForEach-Object { $_.WindowMs } | Sort-Object)
if ($win.Count -gt 0) {
  Write-Output ("Window appear ms: min={0} median={1} max={2} (n={3})" -f $win[0], $win[[int][math]::Floor(($win.Count - 1) / 2)], $win[$win.Count - 1], $win.Count)
}
$ui = @($results | Where-Object { $_.UiReadyMs -ne $null } | ForEach-Object { $_.UiReadyMs } | Sort-Object)
if ($ui.Count -gt 0) {
  Write-Output ("UI ready ms (profile loaded + Pixi mounted): min={0} median={1} max={2} (n={3})" -f $ui[0], $ui[[int][math]::Floor(($ui.Count - 1) / 2)], $ui[$ui.Count - 1], $ui.Count)
} else {
  Write-Output "UI ready ms: no samples (ui_ready was not reported)"
}
$avgPriv = [math]::Round((($results | Measure-Object -Property TotalPrivMB -Average).Average), 1)
$avgWs = [math]::Round((($results | Measure-Object -Property TotalWsMB -Average).Average), 1)
Write-Output ("Memory after {0}s settle (app + WebView2): private avg={1} MB, workingset-sum avg={2} MB" -f $SettleSeconds, $avgPriv, $avgWs)
