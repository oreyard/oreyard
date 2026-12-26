@echo off
rem The oreyard command: Oreyard.exe itself, with words after its name. A terminal does not wait
rem for an app with windows to end, but a .cmd file does, and passes its exit code on.
rem With no words it opens the app, which can stay on in the tray for hours: don't wait for that.
if "%~1"=="" (
  start "" "%~dp0..\Oreyard.exe"
  exit /b 0
)
"%~dp0..\Oreyard.exe" %*
exit /b %errorlevel%
