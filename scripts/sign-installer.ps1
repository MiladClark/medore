# Sign a MEDORE installer for the updater and write latest.json, on a PC
# without the source code: only Node.js and the signing key are needed.
#
#   irm https://raw.githubusercontent.com/mohamadrezasaberian18-lab/medore/main/scripts/sign-installer.ps1 -OutFile sign-installer.ps1
#   powershell -ExecutionPolicy Bypass -File sign-installer.ps1 [-Installer <path>] [-Notes "..."]
#
# Without -Installer it takes the newest MEDORE_*_x64-setup*.exe in Downloads.
# Makes a folder in Downloads with the three files to upload to the GitHub
# release v<version>: the setup .exe, its .sig and latest.json.
# The key must be at %USERPROFILE%\.tauri\medore-updater.key, where
# release.ps1 reads it; installed copies only accept updates signed with it.
param([string]$Installer = '', [string]$Notes = '')
$ErrorActionPreference = 'Stop'

$key = Join-Path (Join-Path $env:USERPROFILE '.tauri') 'medore-updater.key'
if (-not (Test-Path $key)) { throw "The signing key is not on this PC (looked for $key)." }
if (-not (Get-Command npx -ErrorAction SilentlyContinue)) {
    throw 'Node.js is needed. Install it with:  winget install OpenJS.NodeJS.LTS  then open a new PowerShell window and run this again.'
}

$downloads = Join-Path $env:USERPROFILE 'Downloads'
if (-not $Installer) {
    $f = Get-ChildItem $downloads -Filter 'MEDORE_*_x64-setup*.exe' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $f) { throw "No MEDORE_*_x64-setup.exe in $downloads. Pass its path with -Installer." }
    $Installer = $f.FullName
}
$Installer = (Resolve-Path $Installer).Path
if ((Split-Path $Installer -Leaf) -notmatch 'MEDORE_(\d+\.\d+\.\d+)_x64-setup') { throw "Not a MEDORE installer: $Installer" }
$version = $Matches[1]
$exe = "MEDORE_${version}_x64-setup.exe"

# the release's files, under the exact names the updater asks for
$out = Join-Path $downloads "MEDORE-$version-release"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item $Installer (Join-Path $out $exe) -Force
$exePath = Join-Path $out $exe

# sign as `tauri build` does in release.ps1: same key, same password, the
# file name and version in the signed comment
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $key -Raw
if ($null -eq $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = '""' }  # the key was created with the password ""
Push-Location $out
try {
    npx --yes '@tauri-apps/cli@2.12.6' signer sign --app-version $version $exe
    if ($LASTEXITCODE -ne 0) { throw 'Signing failed (see above).' }
} finally { Pop-Location }
$sig = "$exePath.sig"
if (-not (Test-Path $sig)) { throw "No signature was made: $sig" }

# latest.json: what installed copies read to find and check this update
$latest = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = [ordered]@{
        'windows-x86_64' = [ordered]@{
            signature = (Get-Content $sig -Raw).Trim()
            url       = "https://github.com/mohamadrezasaberian18-lab/medore/releases/download/v$version/$exe"
        }
    }
}
# UTF-8 without a byte-order mark, in Windows PowerShell 5 as well
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

Write-Host ''
Write-Host "Upload these three files to the GitHub release v$version :"
Get-ChildItem $out | ForEach-Object { Write-Host ('  {0}   {1} MB' -f $_.Name, [math]::Round($_.Length / 1MB, 2)) }
Write-Host "(in $out)"
if ($env:OS -eq 'Windows_NT') { Invoke-Item $out }
