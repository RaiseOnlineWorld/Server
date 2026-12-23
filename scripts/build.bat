@echo off
rem Builds the ro-server binary.
rem Usage: scripts\build.bat [--debug]   (default: release build)
setlocal
cd /d "%~dp0.."

rem The client build we serve: the one setting is client_build in config\*.toml.
for /f "tokens=2 delims== " %%b in ('findstr /b "client_build" config\production.toml') do set "BUILD=%%~b"

set "PROFILE=release"
if /i "%~1"=="--debug" set "PROFILE=debug"

echo ==^> ro-codegen check (generated protocol code must be current)
cargo run -q -p ro-codegen -- check --catalog catalog --build %BUILD% || exit /b 1

echo ==^> building ro-server (%PROFILE%)
if "%PROFILE%"=="release" (
  cargo build --release -p ro-server || exit /b 1
) else (
  cargo build -p ro-server || exit /b 1
)
echo OK: target\%PROFILE%\ro-server.exe
