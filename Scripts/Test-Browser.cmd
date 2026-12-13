@echo off
rem Runs the app-level browser hand-over self-test against a debug test build of Tsundoku and headless Zen.
node "%~dp0browser-test\run.mjs" %*
