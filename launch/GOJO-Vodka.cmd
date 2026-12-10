@echo off
rem GOJO MOD MENU pour Vodka : double-clic = ouvre vodka-launcher.exe avec le mod.
rem Ligne de commande : GOJO-Vodka.cmd -Game "D:\Jeux\GTA VI\game_scarlett_master.exe"
if "%~1"=="" (powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0GOJO-Vodka.ps1" -Launcher) else (powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0GOJO-Vodka.ps1" %*)
pause
