@echo off
rem Build themedump.exe + usb_hid.dll with the .NET Framework 4.x csc (no SDK needed).
setlocal
set "CSC=%SystemRoot%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%SystemRoot%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
if not exist "%CSC%" (
  echo csc.exe not found - install .NET Framework 4.x
  exit /b 1
)
cd /d "%~dp0"
"%CSC%" /nologo /target:library /out:usb_hid.dll UsbHidStub.cs || exit /b 1
"%CSC%" /nologo /r:usb_hid.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll /out:themedump.exe Program.cs || exit /b 1
echo built themedump.exe
