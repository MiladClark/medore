# Build the MEDORE installer (NSIS) and the signed update files.
#   .\scripts\release.ps1 -Notes "One line about what is new"
# Needs the update-signing key at %USERPROFILE%\.tauri\medore-updater.key
# (never commit it; without it existing installs cannot accept updates).
# Upload the three files it lists (setup .exe, its .sig and latest.json)
# to a GitHub release named after the version, tag v<version>.
param([string]$Notes = '')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'env.ps1')
$key = Join-Path $env:USERPROFILE '.tauri\medore-updater.key'
if (-not (Test-Path $key)) { throw "signing key missing: $key" }
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $key -Raw
if ($null -eq $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = '""' }  # the key was created with the password ""
Push-Location $root
try {
    node scripts/render-icons.mjs | Out-Null
    npx tauri build --bundles nsis 2>&1 | ForEach-Object { $_ } | Select-String -Pattern 'error|warning: unused|Finished|Built application|bundle|Signature|\.exe|\.sig|Info' | ForEach-Object { $_.Line }
} finally { Pop-Location }
$out = Join-Path $root 'src-tauri\target\release\bundle\nsis'

# latest.json: what installed copies read to find and check this update
$version = (Get-Content (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
$exe = "MEDORE_${version}_x64-setup.exe"
$sig = Join-Path $out "$exe.sig"
if (-not (Test-Path $sig)) { throw "no update signature was made: $sig" }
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

Write-Host "Upload these three files to the GitHub release v$version (in $out):"
Get-ChildItem $out | Where-Object { $_.Name -in @($exe, "$exe.sig", 'latest.json') } | ForEach-Object { Write-Host ('  {0}   {1} MB' -f $_.Name, [math]::Round($_.Length / 1MB, 2)) }
