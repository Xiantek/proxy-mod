@echo off
title Konta Minecraft
chcp 65001 >nul
cd /d "%~dp0"
if not exist "program\node.exe" (
  echo Najpierw rozpakuj caly ZIP: prawy przycisk, Wyodrebnij wszystkie.
  pause
  exit /b 1
)
"program\node.exe" "program\konta.js"
if errorlevel 1 pause
