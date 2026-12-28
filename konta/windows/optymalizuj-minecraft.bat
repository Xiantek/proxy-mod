@echo off
title Optymalizacja Minecrafta
chcp 65001 >nul
cd /d "%~dp0"
if not exist "program\node.exe" (
  echo Najpierw rozpakuj caly ZIP: prawy przycisk, Wyodrebnij wszystkie.
  pause
  exit /b 1
)
echo Zamknij Minecrafta, potem nacisnij dowolny klawisz.
pause >nul
"program\node.exe" "program\konta.js" --optymalizuj
if errorlevel 1 (
  pause
  exit /b 1
)
if not exist dane mkdir dane
if not exist "dane\plan-zasilania.txt" (
  for /f "tokens=2 delims=:(" %%a in ('powercfg /getactivescheme') do >"dane\plan-zasilania.txt" echo %%a
)
powercfg /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c >nul 2>&1
if errorlevel 1 (
  echo Ten laptop nie ma planu "Wysoka wydajnosc". Zasilanie zostaje bez zmian.
) else (
  echo Wlaczono plan zasilania "Wysoka wydajnosc". Graj na ladowarce.
)
pause
