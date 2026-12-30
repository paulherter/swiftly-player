@echo off
rem One command for everything: .\dev shows the list. The work is done by scripts\contribute\dev.py.
setlocal
set "DEV_PY=%~dp0scripts\contribute\dev.py"
py -3 -c "import sys; sys.exit(sys.version_info < (3, 9))" >nul 2>&1 && goto with_py
python -c "import sys; sys.exit(sys.version_info < (3, 9))" >nul 2>&1 && goto with_python
echo Python 3.9 or newer is missing. Install it, open a new terminal and run the same command again:
echo   winget install --id Python.Python.3.13 -e
exit /b 1
:with_py
py -3 "%DEV_PY%" %*
exit /b %errorlevel%
:with_python
python "%DEV_PY%" %*
exit /b %errorlevel%
