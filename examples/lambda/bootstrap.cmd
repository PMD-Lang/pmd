@echo off
rem Pmd Lambda local testing on Windows (deploy uses the POSIX bootstrap).
setlocal
set DIR=%~dp0
if exist "%DIR%pmd.exe" (
  "%DIR%pmd.exe" lambda-run "%DIR%src\handler.pds"
) else (
  pmd lambda-run "%DIR%src\handler.pds"
)
exit /b %ERRORLEVEL%
