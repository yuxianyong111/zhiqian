#requires -Version 5.1
<#
  纸签 release 构建脚本（Windows）
  用法:
    powershell -ExecutionPolicy Bypass -File rust-app\build-release.ps1
    powershell -ExecutionPolicy Bypass -File rust-app\build-release.ps1 -Test
    powershell -ExecutionPolicy Bypass -File rust-app\build-release.ps1 -Test -Install

  -Test     构建前先跑 cargo test
  -Install  构建成功后把产物复制为项目根目录的 纸签.exe
#>
param(
    [switch]$Test,
    [switch]$Install
)
$ErrorActionPreference = "Stop"
$crate = $PSScriptRoot
$projectRoot = Split-Path -Parent $crate

# 项目路径含中文时 GNU ld 在默认 target 目录会链接失败：固定到纯英文临时目录
if (-not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = Join-Path ([System.IO.Path]::GetTempPath()) "zhiqian-target"
}

# parking_lot_core 的 build script 需要 dlltool/gcc；PATH 里没有时尝试常见位置
if (-not (Get-Command dlltool.exe -ErrorAction SilentlyContinue)) {
    $candidates = @(
        (Join-Path ([System.IO.Path]::GetTempPath()) "zhiqian-build\binutils\mingw64\bin"),
        "C:\msys64\mingw64\bin",
        "C:\msys64\ucrt64\bin"
    )
    foreach ($dir in $candidates) {
        if (Test-Path (Join-Path $dir "dlltool.exe")) {
            $env:PATH = "$dir;$env:PATH"
            break
        }
    }
}

Push-Location $crate
try {
    if ($Test) {
        & cargo test --offline
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }
    }
    & cargo build --release --offline
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

    $exe = Join-Path $env:CARGO_TARGET_DIR "release\zhiqian.exe"
    if ($Install) {
        $exeName = ([string][char]0x7EB8) + ([char]0x7B7E) + ".exe"
        $dest = Join-Path $projectRoot $exeName
        Copy-Item $exe $dest -Force
        Write-Host "installed -> $dest"
    } else {
        Write-Host "built -> $exe"
    }
} finally {
    Pop-Location
}
