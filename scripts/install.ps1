# Thin wrapper — prefer repo-root install.ps1
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
& (Join-Path $Root "install.ps1") @args
