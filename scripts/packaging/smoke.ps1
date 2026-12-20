param([string]$Installer, [string]$Binary)
$ErrorActionPreference = 'Stop'
$destination = Join-Path $env:TEMP ("offline-smoke-" + [guid]::NewGuid())
$installed = $false
try {
  if ($Installer) {
    $setup = Start-Process -FilePath $Installer -ArgumentList "/S /D=$destination" -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "Installer failed with code $($setup.ExitCode)" }
    $installed = $true
    $Binary = Join-Path $destination 'offline-search.exe'
  }
  $image = [IO.File]::ReadAllBytes($Binary)
  if ([BitConverter]::ToUInt16($image, [BitConverter]::ToInt32($image,60)+4) -ne 0x8664) { throw 'Expected x64 executable' }
  $process = Start-Process -FilePath $Binary -PassThru
  try {
    for ($i = 0; $i -lt 60; $i++) {
      $process.Refresh()
      if ($process.HasExited) { throw 'Executable exited early' }
      if ($process.MainWindowHandle -ne 0 -and $process.MainWindowTitle -eq 'Offline Personal Search Engine') { break }
      Start-Sleep -Milliseconds 500
    }
    if ($i -eq 60) { throw 'Expected visible application window' }
    Start-Sleep -Seconds 2
    if (!$process.CloseMainWindow() -or !$process.WaitForExit(10000) -or $process.ExitCode -ne 0) {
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
