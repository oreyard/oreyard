@echo off
rem The oreyard command: Oreyard.exe itself, with words after its name. A terminal does not wait
rem for an app with windows to end, but a .cmd file does, and passes its exit code on.
"%~dp0..\Oreyard.exe" %*
exit /b %errorlevel%
