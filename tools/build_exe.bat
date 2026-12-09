@echo off
rem Build ulang CariDokumenToko.exe (satu file, portable) dengan Nuitka.
rem Dibuat dari virtual env BERSIH build\venv (hanya openpyxl + pdfplumber + Nuitka), supaya paket lain
rem di Python laptop ini tidak ikut masuk exe. Buat env sekali:
rem   python -m venv build\venv
rem   build\venv\Scripts\python -m pip install openpyxl==3.1.5 pdfplumber==0.11.10 Nuitka==4.4.2 zstandard==0.25.0 ordered-set==4.1.0
rem Compiler MinGW dipakai ulang dari folder unduhan Nuitka aplikasi Survei Lokasi Toko (tidak diunduh lagi).
rem Hasil: Portable\CariDokumenToko.exe + PANDUAN.txt
cd /d "%~dp0.."
set "PY=build\venv\Scripts\python.exe"
if not exist "%PY%" (
  echo Virtual env build\venv belum ada. Lihat petunjuk di atas file ini.
  pause
  exit /b 1
)
set "NUITKA_CACHE_DIR=%CD%\build\nc"
if exist "D:\SD\APLIKASI SURVEI LOKASI\build\nc\downloads" set "NUITKA_CACHE_DIR_DOWNLOADS=D:\SD\APLIKASI SURVEI LOKASI\build\nc\downloads"
"%PY%" -m nuitka --onefile --assume-yes-for-downloads --mingw64 ^
 --enable-plugin=tk-inter --windows-console-mode=disable ^
 --windows-icon-from-ico=assets/ikon.ico --include-data-dir=assets=assets ^
 --company-name=AndraFM --product-name="Cari Dokumen Toko" --file-description="Cari Dokumen Toko" ^
 --file-version=1.1.0.0 --product-version=1.1.0.0 --copyright="(c) 2026 AndraFM" ^
 --onefile-tempdir-spec="{CACHE_DIR}/AndraFM/CariDokumenToko/program/1.1.0" ^
 --nofollow-import-to=unittest,pydoc,doctest,pdb,lib2to3,distutils,setuptools,pip,test,tests,idlelib,turtle,turtledemo,sqlite3,asyncio,xmlrpc,tkinter.test,tkinter.tix,numpy,pandas,PIL.AvifImagePlugin,PIL._avif,PIL.WebPImagePlugin,PIL._webp,PIL.ImageQt,PIL.ImageTk ^
 --noinclude-data-files="tcl/tzdata/**" --noinclude-data-files="tcl/msgs/**" --noinclude-data-files="tk/msgs/**" ^
 --noinclude-data-files="tk/demos/**" --noinclude-data-files="tk/images/**" ^
 --noinclude-data-files="tcl/encoding/euc-*" --noinclude-data-files="tcl/encoding/gb*" --noinclude-data-files="tcl/encoding/big5*" ^
 --noinclude-data-files="tcl/encoding/shiftjis*" --noinclude-data-files="tcl/encoding/jis*" --noinclude-data-files="tcl/encoding/ksc*" ^
 --noinclude-data-files="tcl/encoding/cp9*" --noinclude-data-files="tcl/encoding/cns*" --noinclude-data-files="tcl/encoding/mac*" ^
 --output-dir=build --output-filename=CariDokumenToko.exe app.py
if errorlevel 1 (
  echo BUILD GAGAL - lihat pesan di atas.
  if not defined TANPA_JEDA pause
  exit /b 1
)
if not exist Portable mkdir Portable
copy /y build\CariDokumenToko.exe Portable\ >nul
copy /y PANDUAN.txt Portable\ >nul
echo Selesai: Portable\CariDokumenToko.exe
if not defined TANPA_JEDA pause
