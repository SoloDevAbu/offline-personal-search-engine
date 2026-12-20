param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference = 'Stop'
$destination = Join-Path $env:TEMP ("offline-smoke-" + [guid]::NewGuid())
$setup = Start-Process -FilePath $Installer -ArgumentList "/S /D=$destination" -Wait -PassThru
if ($setup.ExitCode -ne 0) { throw "Installer failed with code $($setup.ExitCode)" }
$binary = Join-Path $destination 'offline-search.exe'
$process = Start-Process -FilePath $binary -PassThru
try {
  for ($i = 0; $i -lt 60; $i++) {
    $process.Refresh()
    if ($process.HasExited) { throw 'Installed executable exited early' }
    if ($process.MainWindowHandle -ne 0) { break }
    Start-Sleep -Milliseconds 500
  }
  if (!$process.CloseMainWindow() -or !$process.WaitForExit(10000) -or $process.ExitCode -ne 0) {
    throw 'Installed application failed window or shutdown check'
  }
} finally {
  if (!$process.HasExited) { $process.Kill() }
}
