@echo off
rem The browser interception prototype (AGENTS.md, Browser Interception): "setup" registers its helper with Zen and
rem Firefox, "pack" packs its extension as the .xpi the browser installs, "test" runs its self-test in a browser of
rem its own, "log" shows the helper's latest lines, "remove" takes the registration away.
node "%~dp0..\tsundoku\browser-prototype\selftest\run.mjs" %*
