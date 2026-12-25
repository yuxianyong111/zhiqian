param(
    [string]$InstallDir = $(if ($env:ZHIQIAN_INSTALL_DIR) { $env:ZHIQIAN_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\Zhiqian' }),
    [string]$DesktopDir = $(if ($env:ZHIQIAN_DESKTOP_DIR) { $env:ZHIQIAN_DESKTOP_DIR } else { [Environment]::GetFolderPath('Desktop') }),
    [string]$StartMenuDir = $(if ($env:ZHIQIAN_STARTMENU_DIR) { $env:ZHIQIAN_STARTMENU_DIR } else { Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs' }),
    [switch]$Force
)
$ErrorActionPreference = 'Stop'
$appTitle = '纸签'
$exeName = 'Zhiqian.exe'
$shell = New-Object -ComObject WScript.Shell

if (-not $Force) {
    $answer = $shell.Popup("确定要卸载纸签吗？`n`n便签文件（默认在「文档\纸签笔记」）不会被删除。", 0, "卸载$appTitle", 4 + 32 + 4096)
    if ($answer -ne 6) { exit 0 }
}

# 先尝试正常关闭（会触发保存）；仍未退出时再结束进程
$running = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'zhiqian' -or $_.ProcessName -eq $appTitle }
foreach ($p in @($running)) {
    if ($p -and -not $p.HasExited) {
        try { [void]$p.CloseMainWindow() } catch { }
    }
}
if ($running) { Start-Sleep -Milliseconds 1800 }
foreach ($p in @($running)) {
    if ($p -and -not $p.HasExited) {
        try { Stop-Process -Id $p.Id -Force } catch { }
    }
}

# 快捷方式
if ($DesktopDir) {
    Remove-Item (Join-Path $DesktopDir "$appTitle.lnk") -Force -ErrorAction SilentlyContinue
}
if ($StartMenuDir) {
    Remove-Item (Join-Path $StartMenuDir "$appTitle.lnk") -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $StartMenuDir "卸载$appTitle.lnk") -Force -ErrorAction SilentlyContinue
}

# 卸载项
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Zhiqian' -Recurse -Force -ErrorAction SilentlyContinue

# 开机自启登记（若设置里开启过）
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Zhiqian' -Force -ErrorAction SilentlyContinue

# 程序目录（笔记不在这个目录里，绝对不会动笔记）
Remove-Item (Join-Path $InstallDir $exeName) -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $InstallDir 'uninstall.ps1') -Force -ErrorAction SilentlyContinue
try {
    Remove-Item $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
} catch { }
if (Test-Path $InstallDir) {
    # 脚本自身占用目录时交给后台命令稍后删除
    Start-Process -FilePath 'cmd.exe' -ArgumentList '/c', "ping -n 2 127.0.0.1 >nul & rmdir /s /q `"$InstallDir`"" -WindowStyle Hidden
}
if (-not $Force) {
    [void]$shell.Popup("纸签已卸载。`n你的便签文件仍保存在「文档\纸签笔记」。", 0, "卸载$appTitle", 64)
}
exit 0
