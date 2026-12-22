@echo off
chcp 65001 >nul
setlocal

rem 用法：pack.bat [輸出的 zip 路徑]　路徑含空白時要加雙引號，檔名請以 .zip 結尾。
rem 沒指定路徑時，存到 %USERPROFILE%\Downloads\web-sandbox.zip。
if not "%~2"=="" (
    echo 錯誤：參數太多。路徑含空白時請用雙引號包起來。
    exit /b 1
)
set "DEST_FILE=%~1"
if not defined DEST_FILE set "DEST_FILE=%USERPROFILE%\Downloads\web-sandbox.zip"
set "LIST_FILE=%TEMP%\web-sandbox-pack-filelist.txt"

git ls-files --cached --others --exclude-standard > "%LIST_FILE%"
if errorlevel 1 (
    echo 錯誤：無法透過 git 取得檔案清單，請確認此資料夾是否為 git 專案。
    del "%LIST_FILE%" >nul 2>&1
    exit /b 1
)

echo 正在壓縮檔案至 "%DEST_FILE%" ...

if exist "%DEST_FILE%" del "%DEST_FILE%"

tar -a -cf "%DEST_FILE%" -T "%LIST_FILE%"
set TAR_ERR=%ERRORLEVEL%
del "%LIST_FILE%" >nul 2>&1

if %TAR_ERR% NEQ 0 (
    echo 錯誤：壓縮過程中發生問題。
    exit /b 1
) else (
    echo 成功！備份檔案已儲存至: "%DEST_FILE%"
)

pause
