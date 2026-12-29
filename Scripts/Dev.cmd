@echo off
rem Starts Tsundoku Dev beside the daily Tsundoku, with its own data: the UI reloads live, and Rust changes rebuild and restart the app.
cd /d "%~dp0..\tsundoku" || exit /b 1
call npm run tauri dev -- --config src-tauri/tauri.dev.conf.json
