@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0..\..\Publish-Portable.ps1" -Project "%~dp0.." -AppName "Tsundoku" -Destination "%~1"
exit /b %errorlevel%
