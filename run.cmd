@echo off
REM LumenShell - double-click or: run.cmd -c "help"
setlocal EnableExtensions
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0"
title LumenShell

set "EXE=%~dp0target\release\lumen.exe"

REM Optional rebuild: set LUMEN_REBUILD=1
if /I "%LUMEN_REBUILD%"=="1" (
  where cargo >nul 2>&1 && cargo build --release --quiet
)

if not exist "%EXE%" if exist "%~dp0target\debug\lumen.exe" (
  set "EXE=%~dp0target\debug\lumen.exe"
)
if not exist "%EXE%" (
  where lumen >nul 2>&1 && set "EXE=lumen"
)
if not exist "%EXE%" if /I not "%EXE%"=="lumen" (
  echo ERROR: lumen.exe not found.
  echo Build with:  cargo build --release
  echo Or double-click: Desktop\Lumen-Rebuild.cmd
  pause
  exit /b 1
)

if "%~1"=="" (
  for %%I in ("%EXE%") do echo Lumen · %%~nxI
)

"%EXE%" %*
set "ERR=%ERRORLEVEL%"
if not "%ERR%"=="0" (
  echo.
  echo LumenShell stopped with code %ERR%
  pause
)
endlocal & exit /b %ERR%
