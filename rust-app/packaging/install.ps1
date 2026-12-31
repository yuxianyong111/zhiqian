param(
    [string]$InstallDir = $(if ($env:ZHIQIAN_INSTALL_DIR) { $env:ZHIQIAN_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\Zhiqian' }),
    [string]$DesktopDir = $(if ($env:ZHIQIAN_DESKTOP_DIR) { $env:ZHIQIAN_DESKTOP_DIR } else { [Environment]::GetFolderPath('Desktop') }),
    [string]$StartMenuDir = $(if ($env:ZHIQIAN_STARTMENU_DIR) { $env:ZHIQIAN_STARTMENU_DIR } else { Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs' }),
    [switch]$NoLaunch,
    [switch]$NoRegistry
)
$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$appTitle = '纸签'
$exeName = 'Zhiqian.exe'
$shell = New-Object -ComObject WScript.Shell
$noRegistry = $NoRegistry -or ($env:ZHIQIAN_NO_REGISTRY -eq '1')
$noLaunch = $NoLaunch -or ($env:ZHIQIAN_NO_LAUNCH -eq '1')

# 1. 正在运行时请用户先从托盘退出，避免覆盖正在使用的程序
$running = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'zhiqian' -or $_.ProcessName -eq $appTitle }
if ($running) {
    [void]$shell.Popup("检测到纸签正在运行。`n请先从托盘菜单选择「退出纸签」，再重新运行安装程序。", 0, "$appTitle 安装", 48)
    exit 1
}

# 2. 复制程序与卸载脚本（按用户安装，不需要管理员权限）
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item (Join-Path $src 'zhiqian.exe') (Join-Path $InstallDir $exeName) -Force
Copy-Item (Join-Path $src 'uninstall.ps1') (Join-Path $InstallDir 'uninstall.ps1') -Force
$exePath = Join-Path $InstallDir $exeName
$uninstallScript = Join-Path $InstallDir 'uninstall.ps1'

function New-AppShortcut([string]$LinkPath, [string]$Target, [string]$Arguments, [string]$Description) {
    $lnk = $shell.CreateShortcut($LinkPath)
    $lnk.TargetPath = $Target
    if ($Arguments) { $lnk.Arguments = $Arguments }
    $lnk.WorkingDirectory = Split-Path -Parent $Target
    $lnk.IconLocation = "$exePath,0"
    $lnk.Description = $Description
    $lnk.Save()
}

# 3. 桌面快捷方式 + 开始菜单快捷方式 + 卸载入口
if ($DesktopDir) {
    New-Item -ItemType Directory -Force -Path $DesktopDir | Out-Null
    New-AppShortcut (Join-Path $DesktopDir "$appTitle.lnk") $exePath '' '纸签 — 极简 Markdown 便签'
}
if ($StartMenuDir) {
    New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null
    New-AppShortcut (Join-Path $StartMenuDir "$appTitle.lnk") $exePath '' '纸签 — 极简 Markdown 便签'
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $unLnk = $shell.CreateShortcut((Join-Path $StartMenuDir "卸载$appTitle.lnk"))
    $unLnk.TargetPath = $ps
    $unLnk.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$uninstallScript`""
    $unLnk.WorkingDirectory = $InstallDir
    $unLnk.IconLocation = "$exePath,0"
    $unLnk.Description = '卸载纸签（不会删除笔记文件）'
    $unLnk.Save()
}

# 4. 写入「应用和功能」卸载项（当前用户）
if (-not $noRegistry) {
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Zhiqian'
    New-Item -Path $key -Force | Out-Null
    Set-ItemProperty -Path $key -Name 'DisplayName' -Value $appTitle
    Set-ItemProperty -Path $key -Name 'DisplayVersion' -Value '0.7.0'
    Set-ItemProperty -Path $key -Name 'Publisher' -Value 'Zhiqian'
    Set-ItemProperty -Path $key -Name 'InstallLocation' -Value $InstallDir
    Set-ItemProperty -Path $key -Name 'DisplayIcon' -Value "$exePath,0"
    Set-ItemProperty -Path $key -Name 'UninstallString' -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallScript`""
    Set-ItemProperty -Path $key -Name 'NoModify' -Value 1 -Type DWord
    Set-ItemProperty -Path $key -Name 'NoRepair' -Value 1 -Type DWord
    $size = (Get-ChildItem $InstallDir -File | Measure-Object -Property Length -Sum).Sum
    Set-ItemProperty -Path $key -Name 'EstimatedSize' -Value ([int]($size / 1KB)) -Type DWord
}

# 5. 启动
if (-not $noLaunch) {
    Start-Process -FilePath $exePath -WorkingDirectory $InstallDir
}
exit 0
