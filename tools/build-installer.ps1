#requires -Version 5.1
<#
  构建单文件安装包：纸签安装包.exe
  用法:
    powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1
    powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1 -Test
    powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1 -SkipBuild

  先调用 rust-app\build-release.ps1 生成并安装为根目录的 纸签.exe，
  再用 Windows 自带的 IExpress 打成一个自解压安装程序：
  双击后静默解压，复制到 %LOCALAPPDATA%\Programs\Zhiqian，
  创建桌面快捷方式、开始菜单快捷方式、卸载入口，并启动纸签。
#>
param(
    [switch]$Test,
    [switch]$SkipBuild,
    [string]$OutputName = "纸签安装包.exe"
)
$ErrorActionPreference = "Stop"
$toolsDir = $PSScriptRoot
$projectRoot = Split-Path -Parent $toolsDir
$crate = Join-Path $projectRoot "rust-app"
$packaging = Join-Path $crate "packaging"

if (-not $SkipBuild) {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $crate "build-release.ps1") -Test:$Test -Install
    if ($LASTEXITCODE -ne 0) { throw "build-release failed ($LASTEXITCODE)" }
}

$exe = Join-Path $projectRoot "纸签.exe"
if (-not (Test-Path $exe)) { throw "找不到 $exe，请先运行 rust-app\build-release.ps1 -Install" }
foreach ($f in @("install.cmd", "install.ps1", "uninstall.ps1")) {
    if (-not (Test-Path (Join-Path $packaging $f))) { throw "缺少打包脚本 rust-app\packaging\$f" }
}

# IExpress 的 SED 配置只接受 ANSI 路径：使用纯英文的暂存目录
$publicDir = $env:PUBLIC
if (-not $publicDir -or -not (Test-Path $publicDir)) { $publicDir = [System.IO.Path]::GetTempPath() }
$stage = Join-Path $publicDir "zhiqian-installer-stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item $exe (Join-Path $stage "zhiqian.exe") -Force
Copy-Item (Join-Path $packaging "install.cmd") $stage -Force
Copy-Item (Join-Path $packaging "install.ps1") $stage -Force
Copy-Item (Join-Path $packaging "uninstall.ps1") $stage -Force

$targetExe = Join-Path $stage "ZhiqianSetup.exe"
$sedPath = Join-Path $stage "zhiqian.sed"
$sed = @"
[Version]
Class=IEXPRESS
SEDVersion=3
[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=0
HideExtractAnimation=1
UseLongFileName=1
InsideCompressed=1
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=
DisplayLicense=
FinishMessage=
TargetName=$targetExe
FriendlyName=Zhiqian
AppLaunched=install.cmd
PostInstallCmd=<None>
AdminQuietInstCmd=install.cmd
UserQuietInstCmd=install.cmd
SourceFiles=SourceFiles
[Strings]
FILE0=zhiqian.exe
FILE1=install.cmd
FILE2=install.ps1
FILE3=uninstall.ps1
[SourceFiles]
SourceFiles0=$stage\
[SourceFiles0]
%FILE0%=
%FILE1%=
%FILE2%=
%FILE3%=
"@
[System.IO.File]::WriteAllText($sedPath, $sed, [System.Text.Encoding]::ASCII)

$iexpress = Join-Path $env:SystemRoot "System32\iexpress.exe"
if (-not (Test-Path $iexpress)) { throw "系统缺少 iexpress.exe，无法生成自解压安装包" }
$proc = Start-Process -FilePath $iexpress -ArgumentList @("/N", "/Q", $sedPath) -PassThru -Wait
if (-not (Test-Path $targetExe)) { throw "IExpress 没有生成安装包（exit $($proc.ExitCode)）" }

$dest = Join-Path $projectRoot $OutputName
Copy-Item $targetExe $dest -Force
Write-Host "installer -> $dest"
