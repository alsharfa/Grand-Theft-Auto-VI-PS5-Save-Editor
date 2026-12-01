@echo off
setlocal
pushd "%~dp0" || exit /b 1
where py >nul 2>nul
if errorlevel 1 goto use_python
py -3 build.py %*
goto finished
:use_python
python build.py %*
:finished
set "build_result=%errorlevel%"
popd
exit /b %build_result%
