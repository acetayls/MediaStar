@echo off
rem Capture reseau d'une console sans Wireshark : voir capture.ps1 et LISEZ-MOI.md.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0capture.ps1" %*
