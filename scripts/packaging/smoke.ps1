param([string]$Installer, [string]$Binary)
$ErrorActionPreference = 'Stop'
# A process can own multiple top-level windows during WebView2 startup.
# Select by owner and visible title instead of Process.MainWindowHandle.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class SmokeWindow {
    private delegate bool Visitor(IntPtr window, IntPtr data);
    [DllImport("user32.dll")]
    private static extern bool EnumWindows(Visitor visitor, IntPtr data);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowText(IntPtr window, StringBuilder text, int capacity);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);

    public static bool Check(uint pid, bool close) {
        bool found = false;
        EnumWindows(delegate(IntPtr window, IntPtr unused) {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner != pid || !IsWindowVisible(window)) return true;
            var title = new StringBuilder(256);
            GetWindowText(window, title, title.Capacity);
            if (title.ToString() != "Offline Personal Search Engine") return true;
            const uint WM_CLOSE = 0x0010;
            found = !close || PostMessage(window, WM_CLOSE, IntPtr.Zero, IntPtr.Zero);
            return false;
        }, IntPtr.Zero);
        return found;
    }
}
'@
$destination = Join-Path $env:TEMP ("offline-smoke-" + [guid]::NewGuid())
$installed = $false
try {
  if ($Installer) {
    $setup = Start-Process -FilePath $Installer -ArgumentList "/S /D=$destination" -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "Installer failed with code $($setup.ExitCode)" }
    $installed = $true
    $Binary = Join-Path $destination 'offline-search.exe'
  }
  if ($Installer) {
    & node scripts/packaging/pdf.mjs $Binary $destination
    if ($LASTEXITCODE -ne 0) { throw "Installed PDF extraction failed" }
  }
  $image = [IO.File]::ReadAllBytes($Binary)
  if ([BitConverter]::ToUInt16($image, [BitConverter]::ToInt32($image,60)+4) -ne 0x8664) { throw 'Expected x64 executable' }
  $process = Start-Process -FilePath $Binary -PassThru
  try {
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
      $process.Refresh()
      if ($process.HasExited) { throw 'Executable exited early' }
      if ([SmokeWindow]::Check($process.Id, $false)) { break }
      if ($deadline.Elapsed.TotalSeconds -ge 60) { throw 'Expected visible application window' }
      Start-Sleep -Milliseconds 500
    }
    Start-Sleep -Seconds 2
    if (-not [SmokeWindow]::Check($process.Id, $true) -or !$process.WaitForExit(10000) -or $process.ExitCode -ne 0) {
      throw 'Application failed shutdown check'
    }
  } finally {
    if (!$process.HasExited) { $process.Kill() }
  }
} finally {
  if ($installed) {
    $remove = Start-Process -FilePath (Join-Path $destination 'uninstall.exe') -ArgumentList '/S' -Wait -PassThru
    if ($remove.ExitCode -ne 0 -or (Test-Path $Binary)) { throw 'NSIS uninstall failed' }
    if (Test-Path $destination) { Remove-Item -LiteralPath $destination -Recurse -Force }
  }
}
