@echo off
rem Starts ro-server. The binary reads secrets (RO_DB_URL, RO_ADMIN_TOKEN) from .env itself.
rem Usage: scripts\start.bat [development|production] [--debug]
rem   development (default) uses config\development.toml, production uses config\production.toml.
rem   --debug runs the debug build instead of the release build.
setlocal
cd /d "%~dp0.."

set "MODE=development"
set "PROFILE=release"
:args
if "%~1"=="" goto run
if /i "%~1"=="development" (set "MODE=development" & shift & goto args)
if /i "%~1"=="production" (set "MODE=production" & shift & goto args)
if /i "%~1"=="--debug" (set "PROFILE=debug" & shift & goto args)
echo unknown argument: %~1 1>&2
exit /b 2

:run
set "BIN=target\%PROFILE%\ro-server.exe"
if not exist "%BIN%" (
  echo missing %BIN%: run scripts\build.bat first 1>&2
  exit /b 1
)
"%BIN%" --config "config\%MODE%.toml"
