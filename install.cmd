@echo off
REM Double-click installer for Windows — runs install.ps1
setlocal
cd /d "%~dp0"
title LumenShell installer

where powershell >nul 2>&1 || (
  echo PowerShell is required.
  pause
  exit /b 1
)

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
set "ERR=%ERRORLEVEL%"
if not "%ERR%"=="0" (
  echo.
  echo Install finished with code %ERR%
  pause
)
endlocal & exit /b %ERR%
