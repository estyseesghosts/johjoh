# Dot-source in PowerShell before building on Windows:  . tools/dev-env.ps1
# Puts rustup's cargo and a MinGW-w64 gcc/windres (needed by GPUI's build
# script) ahead of devkitPro's msys2 tools, which cannot build Windows GUIs.
$mingw = if ($env:JOHJOH_MINGW) { $env:JOHJOH_MINGW } else { "$env:USERPROFILE\tools\winlibs-16.2.0-msvcrt-r3\mingw64\bin" }
if (-not (Test-Path "$mingw\windres.exe")) { Write-Warning "no MinGW-w64 at $mingw; set JOHJOH_MINGW" }
$env:PATH = "$mingw;$env:USERPROFILE\.cargo\bin;$env:PATH"
