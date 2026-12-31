@echo off
rem Runs the browser hand-over self-test in a Chromium-based browser: a debug test build of Tsundoku and headless Edge.
node "%~dp0browser-test\chromium.mjs" %*
