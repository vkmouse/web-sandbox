@echo off
chcp 65001 >nul
cd /d "%~dp0"
set "WEB_SANDBOX_DB_PATH=%~dp0data\web-sandbox.sqlite3"
set "WEB_SANDBOX_WEBVIEWS_DIR=%~dp0data\webviews"
set "OUT=web-sandbox-app\target\x86_64-pc-windows-gnu\release"

if not exist "%OUT%\web-sandbox-app.exe" (
    echo 找不到 %OUT%\web-sandbox-app.exe，請先執行 build.bat 編譯。
    pause
    exit /b 1
)

rem 只關掉不是 MCP client 啟動的舊實例；MCP 啟動的（命令列有 --mcp）不動，
rem 它若佔用同一份資料，新啟動的程式會因單一實例鎖而結束，錯誤會顯示在下方。
powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='web-sandbox-app.exe'\" | Where-Object { $_.CommandLine -notmatch '--mcp' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }" >nul 2>&1
timeout /t 1 /nobreak >nul
copy /Y WebView2Loader.dll "%OUT%\" >nul
del "%OUT%\web-sandbox-error.log" >nul 2>&1
start "" "%OUT%\web-sandbox-app.exe"

rem 等幾秒確認程式還在；一啟動就結束（閃退）時，把原因顯示出來。
timeout /t 3 /nobreak >nul
tasklist /FI "IMAGENAME eq web-sandbox-app.exe" 2>nul | find /I "web-sandbox-app.exe" >nul
if errorlevel 1 (
    echo.
    echo 程式啟動後馬上結束了。
    if exist "%OUT%\web-sandbox-error.log" (
        type "%OUT%\web-sandbox-error.log"
    ) else (
        echo 沒有錯誤記錄，通常是執行檔還是舊版（舊版需要 WEB_SANDBOX_DATA_DIR）。請先執行 build.bat 重新編譯再試。
    )
    pause
)
