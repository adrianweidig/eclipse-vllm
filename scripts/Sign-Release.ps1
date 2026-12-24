# Run on a trusted Windows release machine with PowerShell 7.
# The build jobs have no signing credentials. Run only on reviewed artifacts.
[CmdletBinding(DefaultParameterSetName='Sign')]
param(
    [Parameter(Mandatory, ParameterSetName='Init')][switch]$Initialize,
    [Parameter(Mandatory, ParameterSetName='Sign')][string]$Directory
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$IsWindows) { throw 'This signing helper uses per-user Windows data protection.' }
$root = Split-Path -Parent $PSScriptRoot
$cli = Join-Path $root 'node_modules/@tauri-apps/cli/tauri.js'
$vault = Join-Path $env:LOCALAPPDATA 'Eclipse vLLM Signing'
$key = Join-Path $vault 'updates.dpapi'
$public = Join-Path $vault 'updates.pub'
$scope = [Security.Cryptography.DataProtectionScope]::CurrentUser
$utf8 = [Text.UTF8Encoding]::new($false)
if ($Initialize) {
    if (Test-Path -LiteralPath $vault) { throw 'Signing folder already exists. Never rotate an installed key here.' }
    $dir = New-Item -ItemType Directory -Path $vault
    $acl = Get-Acl -LiteralPath $vault
    $acl.SetAccessRuleProtection($true, $false)
    $owner = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $acl.SetAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
        $owner, 'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
    Set-Acl -LiteralPath $vault -AclObject $acl
    $tmp = Join-Path $dir.FullName 'updates'
    try {
        # The CLI can echo secret material. Never forward its output.
        & node $cli signer generate --ci -w $tmp *> $null
        if ($LASTEXITCODE -ne 0) { throw 'Tauri key generation failed.' }
        $bytes = [IO.File]::ReadAllBytes($tmp)
        try {
            $sealed = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, $scope)
            [IO.File]::WriteAllBytes($key, $sealed)
            $test = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($key), $null, $scope)
            if (![Security.Cryptography.CryptographicOperations]::FixedTimeEquals($test, $bytes)) {
                throw 'Cannot read signing key.'
            }
        } finally {
            [Array]::Clear($bytes)
            if (Test-Path variable:test) { [Array]::Clear($test) }
        }
    } finally {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp }
    }
    Write-Output 'Signing key saved with current-user protection. Only the public key belongs in tauri.conf.json.'
    [IO.File]::ReadAllText($public).Trim()
    return
}

$config = Get-Content -LiteralPath (Join-Path $root 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
$v = $config.version
if ($v -cnotmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') { throw 'Use a stable version.' }
if ($config.plugins.updater.pubkey -cne [IO.File]::ReadAllText($public).Trim()) { throw 'Public key mismatch.' }
$dest = (Resolve-Path -LiteralPath $Directory).Path
$base = "https://github.com/adrianweidig/eclipse-vllm/releases/download/v$v"
$targets = [ordered]@{
    'windows-aarch64' = 'windows-arm64-setup.exe'
    'windows-x86_64'  = 'windows-x64-setup.exe'
    'darwin-aarch64'  = 'macos-universal.app.tar.gz'
    'darwin-x86_64'   = 'macos-universal.app.tar.gz'
    'linux-x86_64-deb' = 'linux-amd64.deb'
    'linux-x86_64-appimage' = 'linux-amd64.AppImage'
}
$manifest = [ordered]@{
    version = $v
    platforms = [ordered]@{}
}
function Write-ArtifactSignature([string]$File) {
    & node $cli signer sign --app-version $v $File *> $null
    if ($LASTEXITCODE -ne 0) { throw "Tauri failed to sign $File" }
    $s = [IO.File]::ReadAllText("$File.sig").Trim()
    $meta = $utf8.GetString([Convert]::FromBase64String($s))
    if (!$meta.Contains("version:$v")) { throw 'Missing version binding.' }
    return $s
}
$files = @((@($targets.Values) + @('macos-universal.dmg')) | Sort-Object -Unique)
$names = @($files | ForEach-Object { "Eclipse-vLLM-$v-$_" })
$present = @(Get-ChildItem -LiteralPath $dest -File -Force)
if ($present.Count -ne $names.Count -or ($present | Where-Object { $_.Name -cnotin $names -or $_.LinkType -or !$_.Length })) {
    throw 'Stage only the matching release packages in a dedicated directory.'
}
$private = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($key), $null, $scope)
$previous = $env:TAURI_SIGNING_PRIVATE_KEY
$pass = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
try {
    $env:TAURI_SIGNING_PRIVATE_KEY = $utf8.GetString($private).Trim()
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
    foreach ($suffix in $files) {
        $name = "Eclipse-vLLM-$v-$suffix"
        $sig = Write-ArtifactSignature (Join-Path $dest $name)
        foreach ($target in $targets.Keys) {
            if ($targets[$target] -eq $suffix) {
                $manifest.platforms[$target] = [ordered]@{ url = "$base/$name"; signature = $sig }
            }
        }
    }
    $index = Join-Path $dest 'latest.json'
    [IO.File]::WriteAllText($index, ($manifest | ConvertTo-Json -Depth 6 -Compress), $utf8)
    $null = Write-ArtifactSignature $index
} finally {
    $env:TAURI_SIGNING_PRIVATE_KEY = $previous
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $pass
    [Array]::Clear($private)
}
$rows = foreach ($file in (Get-ChildItem -LiteralPath $dest -File | Sort-Object Name)) {
    (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $file.Name
}
[IO.File]::WriteAllLines((Join-Path $dest 'SHA256SUMS.txt'), [string[]]$rows, $utf8)
Write-Output "Signed $($files.Count) release files and the update manifest for $v."
