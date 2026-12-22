@echo off
chcp 65001 >nul
setlocal

rem Rust version of the Docker image. Pinned so builds are reproducible; to upgrade, change this line and update Cargo.lock too.
set "RUST_VERSION=1.100.1"

echo [1/2] Building UI (web-sandbox-ui)...

pushd web-sandbox-ui
if not exist node_modules (
    wsl bash -ic "npm install"
    if errorlevel 1 goto :error_popd
)

wsl bash -ic "npm run build"
if errorlevel 1 goto :error_popd
popd

echo UI build finished. Output: web-sandbox-ui\dist

echo [2/2] Building API (web-sandbox-app)...

>Dockerfile echo FROM rust:%RUST_VERSION%
echo.>> Dockerfile
echo RUN apt-get update ^&^& apt-get install -y --no-install-recommends mingw-w64 ^&^& rm -rf /var/lib/apt/lists/*>> Dockerfile
echo.>> Dockerfile
echo RUN rustup target add x86_64-pc-windows-gnu>> Dockerfile
echo.>> Dockerfile
echo ENV CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc>> Dockerfile
echo.>> Dockerfile
echo WORKDIR /app>> Dockerfile
echo.>> Dockerfile
echo CMD ["cargo", "build", "--release", "--target", "x86_64-pc-windows-gnu"]>> Dockerfile

wslc build -t rust-win-cross .
if errorlevel 1 goto :error

del Dockerfile

wslc run --rm ^
    -v "%cd%:/workspace" ^
    -v "%cd%\web-sandbox-app\target\cargo-registry:/usr/local/cargo/registry" ^
    -v "%cd%\web-sandbox-app\target\cargo-git:/usr/local/cargo/git" ^
    -w /workspace/web-sandbox-app ^
    rust-win-cross
if errorlevel 1 goto :error

rem WebView2Loader.dll (shipped in the project root) must sit next to the exe.
rem Copy it here so starting the exe without run.bat (for example from an MCP client) works too.
copy /Y WebView2Loader.dll "web-sandbox-app\target\x86_64-pc-windows-gnu\release\" >nul
if errorlevel 1 echo Warning: could not copy WebView2Loader.dll to the output folder. The exe may fail to start.

echo.
echo Build finished. exe: web-sandbox-app\target\x86_64-pc-windows-gnu\release\web-sandbox-app.exe
goto :end

:error_popd
popd

:error
echo.
echo Build failed.

:end
pause
