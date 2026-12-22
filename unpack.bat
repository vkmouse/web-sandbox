@echo off
chcp 65001 >nul
setlocal

rem 用法：unpack.bat [要解壓縮的 zip 路徑]　路徑含空白時要加雙引號。
rem 沒指定路徑時，讀取 %USERPROFILE%\Downloads\web-sandbox.zip。
if not "%~2"=="" (
    echo 錯誤：參數太多。路徑含空白時請用雙引號包起來。
    exit /b 1
)
set "SRC_FILE=%~1"
if not defined SRC_FILE set "SRC_FILE=%USERPROFILE%\Downloads\web-sandbox.zip"

if not exist "%SRC_FILE%" (
    echo 錯誤：找不到壓縮檔 "%SRC_FILE%"
    exit /b 1
)

echo 正在解壓縮 "%SRC_FILE%" 到目前目錄 ...

tar -xf "%SRC_FILE%" -C .

if errorlevel 1 (
    echo 錯誤：解壓縮過程中發生問題，未刪除原始檔案。
    exit /b 1
)

echo 成功！檔案已解壓縮至目前目錄

del "%SRC_FILE%"
if errorlevel 1 (
    echo 警告：無法刪除原始壓縮檔。
) else (
    echo 原始壓縮檔 "%SRC_FILE%" 已刪除。
)

pause
