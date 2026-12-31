@echo off
rem Tries Page Restyling's marks on a page of their own, in headless Zen and Edge. Tsundoku isn't needed.
node "%~dp0marks-test\run.mjs" %*
