# oputmaze: pasang semua kebutuhan di Windows 10/11.
# Jalankan di PowerShell (bukan sebagai admin juga boleh):
#   powershell -ExecutionPolicy Bypass -File setup-windows.ps1
# Yang dipasang (kalau belum ada): Python 3.12 + pycairo + Pillow + numpy, ffmpeg, Git for Windows, Node.js LTS, Claude Code.

$ErrorActionPreference = "Continue"
function Have($cmd) { return [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
function RefreshPath {
    $m = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $u = [Environment]::GetEnvironmentVariable("Path", "User")
    $env:Path = "$m;$u;$env:LOCALAPPDATA\Microsoft\WinGet\Links;$env:USERPROFILE\.local\bin"
}
function WingetInstall($id, $name) {
    Write-Host "== $name ($id)" -ForegroundColor Cyan
    winget install --id $id -e --silent --accept-package-agreements --accept-source-agreements
    RefreshPath
}

if (-not (Have "winget")) {
    Write-Host "winget tidak ada. Pasang 'App Installer' dari Microsoft Store, lalu jalankan skrip ini lagi." -ForegroundColor Red
    exit 1
}
RefreshPath

# Python 3.12 (alias Microsoft Store 'python.exe' di WindowsApps tidak dihitung)
$py = $null
if (Have "py") { $py = "py" }
elseif ((Have "python") -and -not ((Get-Command python).Source -like "*WindowsApps*")) { $py = "python" }
if (-not $py) { WingetInstall "Python.Python.3.12" "Python 3.12"; if (Have "py") { $py = "py" } else { $py = "python" } }
Write-Host "== paket Python: pycairo pillow numpy" -ForegroundColor Cyan
& $py -m pip install --upgrade pip
& $py -m pip install --upgrade pycairo pillow numpy

if (-not (Have "ffmpeg")) { WingetInstall "Gyan.FFmpeg" "ffmpeg" }
if (-not (Have "git")) { WingetInstall "Git.Git" "Git for Windows (dibutuhkan Claude Code)" }
if (-not (Have "node")) { WingetInstall "OpenJS.NodeJS.LTS" "Node.js LTS (cadangan untuk Sculta)" }

if (-not (Have "claude")) {
    Write-Host "== Claude Code (pemasang resmi Anthropic)" -ForegroundColor Cyan
    Invoke-RestMethod https://claude.ai/install.ps1 | Invoke-Expression
    RefreshPath
}

Write-Host ""
Write-Host "Ringkasan:" -ForegroundColor Green
foreach ($c in @("py", "python", "ffmpeg", "git", "node", "claude")) {
    $g = Get-Command $c -ErrorAction SilentlyContinue
    if ($g) { Write-Host ("  OK   {0}: {1}" -f $c, $g.Source) } else { Write-Host ("  --   {0}: belum ada" -f $c) -ForegroundColor Yellow }
}
& $py -c "import cairo, PIL, numpy; print('  OK   pycairo', cairo.version, '/ Pillow', PIL.__version__, '/ numpy', numpy.__version__)"
Write-Host ""
Write-Host "Langkah terakhir: buka terminal baru, ketik  claude  lalu masuk dengan akun Claude kamu (sekali saja)." -ForegroundColor Green
Write-Host "Setelah itu buka oputmaze dan tekan 'Cek alat' untuk memastikan semuanya hijau."
