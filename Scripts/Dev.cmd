@echo off
rem Starts Tsundoku Dev beside the daily Tsundoku, with its own data: the UI reloads live (with local Fuzen-Kit JS/CSS), and Rust changes rebuild and restart the app. Pass -LocalRust for local Fuzen-Kit Rust crates.
if exist "%~dp0..\..\Start-Dev.ps1" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0..\..\Start-Dev.ps1" -Project "%~dp0.." -AppName "Tsundoku" %*
    exit /b %errorlevel%
)
cd /d "%~dp0..\tsundoku" || exit /b 1
call npm run tauri dev -- --config src-tauri/tauri.dev.conf.json
