@echo off
rem The browser interception prototype (AGENTS.md, Browser Interception): "setup" registers its helper with Zen and
rem Firefox, "test" runs its self-test in a browser of its own, "log" shows the helper's latest lines, "remove" takes
rem the registration away.
node "%~dp0..\tsundoku\browser-prototype\selftest\run.mjs" %*
