# Exercise the generated Tauri installer and its uninstaller without ever running
# the production Setup in a profile that may already have Alloy installed.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$target = (Resolve-Path -LiteralPath (Join-Path $root 'target')).Path
$nsis = Join-Path $target 'release\nsis\x64'
$compiler = Get-ChildItem -LiteralPath (Join-Path $env:LOCALAPPDATA 'tauri') -Directory -Filter 'NSIS-*' |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'makensis.exe') } |
    Sort-Object -Property LastWriteTime -Descending | Select-Object -First 1
if (!$compiler) { throw 'Build the NSIS installer first.' }

# Do not install any prerequisite in a test. Use the same WebView2 lookup as Tauri.
$client = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$machine = [Microsoft.Win32.Registry]::GetValue("HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\$client", 'pv', $null)
$user = [Microsoft.Win32.Registry]::GetValue("HKEY_CURRENT_USER\SOFTWARE\$client", 'pv', $null)
if (!$machine -and !$user) { throw 'WebView2 must already be present to exercise setup.' }

$id = [Guid]::NewGuid().ToString('N')
$name = "Alloy Setup Test $id"
$productKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
if (Test-Path -LiteralPath $productKey) { throw 'Test identity is in use.' }
$testRoot = Join-Path $target "setup-check-$id"
$work = Join-Path $testRoot 'build'
$install = Join-Path $testRoot 'installed'
$source = Join-Path $testRoot 'alloy.exe'
if (Test-Path -LiteralPath $testRoot) { throw 'Expected a fresh test directory.' }
New-Item -ItemType Directory -Path $testRoot | Out-Null
& node (Join-Path $PSScriptRoot 'installer.mjs') $id
if ($LASTEXITCODE -ne 0) { throw 'The release payload did not verify.' }

Copy-Item -LiteralPath $nsis -Destination $work -Recurse
$template = Join-Path $work 'installer.nsi'
$code = [IO.File]::ReadAllText($template)
if (!$code.Contains('!define INSTALLMODE "currentUser"')) { throw 'This test is only for per-user builds.' }
$appInfo = (Get-Item -LiteralPath $source).VersionInfo
if ($appInfo.ProductName -ne 'Alloy' -or $appInfo.CompanyName -ne 'Alloy' -or
    !$code.Contains('!define PRODUCTNAME "Alloy"') -or !$code.Contains('!define MANUFACTURER "Alloy"') -or
    !$code.Contains('!define MAINBINARYNAME "alloy"') -or !$code.Contains('!define BUNDLEID "com.harness.desktop"') -or
    !$code.Contains('!define VERSION "' + $appInfo.ProductVersion + '"')) {
    throw 'The packaged app and installer must agree on Alloy branding and preserve the original data identifier.'
}
# The same installer sections, headers and resources as the release. Redirect
# identity and registration to one throwaway key removed by the uninstaller.
$defines = @{
    'PRODUCTNAME' = $name
    'MANUFACTURER' = $name
    'BUNDLEID' = "com.harness.setupcheck.$id"
    'MAINBINARYSRCPATH' = $source
    'MANUPRODUCTKEY' = '${UNINSTKEY}'
}
foreach ($key in $defines.Keys) {
    $pattern = '(?m)^!define ' + $key + ' "[^"\r\n]*"'
    if ([regex]::Matches($code,$pattern).Count -ne 1) { throw "Unexpected template for $key" }
    $code = [regex]::Replace($code,$pattern,('!define ' + $key + ' "' + $defines[$key].Replace('$','$$') + '"'))
}
if ($code.Contains('"com.harness.desktop"') -or !$code.Contains('!define MANUPRODUCTKEY "${UNINSTKEY}"')) {
    throw 'Test isolation failed.'
}
[IO.File]::WriteAllText($template,$code,[Text.UTF8Encoding]::new($false))
Push-Location -LiteralPath $work
try {
    & (Join-Path $compiler.FullName 'makensis.exe') /V2 /INPUTCHARSET UTF8 'installer.nsi'
    if ($LASTEXITCODE -ne 0) { throw 'Unable to compile the isolated setup.' }
} finally { Pop-Location }

$setup = Join-Path $work 'nsis-output.exe'
if ((Get-Item -LiteralPath $setup).VersionInfo.FileDescription -ne $name) { throw 'Wrong installer identity.' }
if (Test-Path -LiteralPath $install) { throw 'Unexpected installation target.' }
$process = Start-Process -FilePath $setup -ArgumentList "/S /NS /D=$install" -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Installer exit code $($process.ExitCode)" }
$registered = Get-ItemProperty -LiteralPath $productKey
$uninstall = Join-Path $install 'uninstall.exe'
if ($registered.DisplayName -ne $name -or $registered.InstallLocation.Trim('"') -ne $install -or
    $registered.UninstallString.Trim('"') -ne $uninstall -or (Resolve-Path -LiteralPath $install).Path -ne $install -or
    (Get-Item -LiteralPath $install).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
    throw 'The QA registration does not match the test folder.'
}
try {
    $installedFiles = @(Get-ChildItem -LiteralPath $install -Recurse -File)
    if ($installedFiles.Count -ne 20) { throw 'Unexpected file count.' }
    foreach ($file in $installedFiles) {
        if ($file.FullName -eq $uninstall) { continue }
        $relative = $file.FullName.Substring($install.Length + 1)
        $original = if ($relative -eq 'alloy.exe') { $source } else { Join-Path (Join-Path $root 'src-tauri') $relative }
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $original).Hash) {
            throw "Mismatch in $relative"
        }
    }
    Write-Output "PASS Installed $($registered.DisplayVersion) and verified all 19 payload files with the release hashes."
} finally {
    # Never use /DELETEAPPDATA or /R. This executable only owns the new test folder.
    $process = Start-Process -FilePath $uninstall -ArgumentList '/S' -WorkingDirectory $testRoot -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "Uninstaller exit code $($process.ExitCode)" }
}
if ((Test-Path -LiteralPath $productKey) -or (Test-Path -LiteralPath (Join-Path $install 'alloy.exe')) -or
    (Test-Path -LiteralPath (Join-Path $install 'resources'))) {
    throw 'The uninstaller left test files or registration behind.'
}
Write-Output 'PASS Removed the isolated test package and its registration.'
