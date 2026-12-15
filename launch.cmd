@echo off
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "openskydive.exe" (
    start "" "openskydive.exe"
    exit /b 0
)
if exist "target\release\openskydive.exe" (
    start "" "target\release\openskydive.exe"
    exit /b 0
)
echo Building OpenSkyDive for first launch...
if not exist "node_modules" call npm.cmd install
call npm.cmd run build
cargo build --release -p openskydive --features custom-protocol
if exist "target\release\openskydive.exe" (
    start "" "target\release\openskydive.exe"
)
