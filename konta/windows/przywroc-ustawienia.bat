@echo off
title Przywracanie ustawien Minecrafta
chcp 65001 >nul
cd /d "%~dp0"
echo Zamknij Minecrafta, potem nacisnij dowolny klawisz.
pause >nul
"program\node.exe" "program\konta.js" --cofnij
if exist "dane\plan-zasilania.txt" (
  for /f "tokens=1" %%a in ('type "dane\plan-zasilania.txt"') do powercfg /setactive %%a
  del "dane\plan-zasilania.txt"
  echo Przywrocono poprzedni plan zasilania.
)
pause
