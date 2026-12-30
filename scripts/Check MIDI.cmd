@echo off
setlocal
pushd "%~dp0" || exit /b 1
echo NTS-3 Mouse hardware check
echo Disconnect the app's MIDI input first. This check never controls the mouse.
powershell.exe -NoLogo -NoProfile -NonInteractive -Command "& '.\nts3-mouse.exe' --check-midi 60 2>&1 | ForEach-Object { $_.ToString() }; exit $LASTEXITCODE"
set "result=%ERRORLEVEL%"
popd
pause
exit /b %result%
