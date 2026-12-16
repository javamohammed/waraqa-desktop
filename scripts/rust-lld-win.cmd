@echo off
setlocal
for /f "delims=" %%I in ('rustc --print sysroot') do set "RUST_SYSROOT=%%I"
"%RUST_SYSROOT%\lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe" %*
exit /b %ERRORLEVEL%
