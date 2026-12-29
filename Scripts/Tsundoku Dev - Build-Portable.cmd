@echo off
rem Builds Tsundoku Dev as an optimized app in D:\Dev\Apps\Tsundoku Dev and opens it. The daily Tsundoku keeps running, untouched.
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0..\..\Publish-Portable.ps1" -Project "%~dp0.." -AppName "Tsundoku" -Dev -Destination "%~1"
exit /b %errorlevel%
