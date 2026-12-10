@echo off
rem GOJO MOD MENU pour Darner : GOJO-Darner.cmd "D:\Jeux\GTA VI\game_scarlett_master.exe"
if "%~1"=="" (echo Donne le chemin de game_scarlett_master.exe : GOJO-Darner.cmd "D:\Jeux\...\game_scarlett_master.exe" ^& pause ^& exit /b 1)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0GOJO-Darner.ps1" -Game "%~1"
pause
