# Windows maintainer build. No system-wide changes or runtime downloads.
[CmdletBinding()]
param([switch]$VerifyOnly)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$work = Join-Path $root 'target\media'
$out = Join-Path $root 'src-tauri\resources\media'
$source = 'ffmpeg-9.1.tar.xz'
$sourceHash = '1A4D394AE63D190A526CD052EB4415C156B5C5E2DF37EFAB41A7DE0B8FDE2433'
$files = 'ffmpeg.exe','ffprobe.exe',$source,'LICENSE.txt','NOTICE.txt','build-media.ps1'
function Assert-MediaHash([string]$Path, [string]$Hash) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Hash) { throw "Checksum mismatch for $Path" }
}
function Get-MediaDependency([string]$Url, [string]$Hash) {
    $package = Join-Path $work (Split-Path -Leaf $Url)
    if (-not (Test-Path -LiteralPath $package -PathType Leaf)) { Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $package }
    Assert-MediaHash $package $Hash
    return $package
}
function Test-MediaPackage {
    $manifest = Get-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt')
    foreach ($file in $files) {
        $entry = @($manifest | Where-Object { $_.EndsWith("  $file") })
        if ($entry.Count -ne 1) { throw "Missing $file checksum" }
        Assert-MediaHash (Join-Path $out $file) $entry[0].Substring(0, 64)
    }
    Assert-MediaHash (Join-Path $out $source) $sourceHash
    Write-Output 'Verified offline video helpers and corresponding source.'
}
if ($VerifyOnly) { Test-MediaPackage; return }
New-Item -ItemType Directory -Force -Path $work, $out | Out-Null
$archive = Get-MediaDependency "https://ffmpeg.org/releases/$source" $sourceHash
$make = Get-MediaDependency 'https://repo.msys2.org/msys/x86_64/make-4.4.1-3-x86_64.pkg.tar.zst' 'AF0BDBA17F06FE037F0194069ADAA31A8FE45F1A11381501896AEA1FAE37BD5D'
$nasm = Get-MediaDependency 'https://www.nasm.us/pub/nasm/releasebuilds/2.16.03/win64/nasm-2.16.03-win64.zip' '3EE4782247BCB874378D02F7EAB4E294A84D3D15F3F6EE2DE2F47A46AA7226E6'
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$envScript = & $vswhere -version '[17.0,18.0)' -latest -products '*' -find '**\vcvars64.bat' | Select-Object -First 1
if (-not $envScript) { throw 'Visual Studio 2022 C++ tools are required.' }
$bash = Join-Path $env:ProgramFiles 'Git\bin\bash.exe'
& $env:ComSpec /d /c ('call "' + $envScript + '" >nul && set') | ForEach-Object {
    if ($_ -match '^(PATH|INCLUDE|LIB|LIBPATH|VCToolsInstallDir|WindowsSdkDir|WindowsSDKVersion)=(.*)$') {
        [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
    }
}
$env:CHERE_INVOKING = '1'
$env:MSYS2_PATH_TYPE = 'inherit'
$env:SOURCE_DATE_EPOCH = '1795134000'
Push-Location -LiteralPath $work
try {
    if (-not (Test-Path -LiteralPath 'ffmpeg-9.1/configure')) { tar.exe -xf $archive; if ($LASTEXITCODE) { throw 'Cannot unpack FFmpeg' } }
    tar.exe -xf $make usr/bin/make.exe
    if ($LASTEXITCODE) { throw 'Cannot unpack GNU Make' }
    tar.exe -xf $nasm
    if ($LASTEXITCODE) { throw 'Cannot unpack NASM' }
    $build = @'
set -eu
export PATH="$PWD/usr/bin:$PWD/nasm-2.16.03:$(dirname "$(command -v cl.exe)"):/usr/bin:$PATH"
mkdir -p build
cd build
../ffmpeg-9.1/configure --toolchain=msvc --arch=x86_64 --target-os=win64 \
  --disable-autodetect --disable-network --disable-doc --disable-debug --disable-avdevice \
  --disable-everything --disable-ffplay --enable-ffmpeg --enable-ffprobe --enable-w32threads \
  --enable-protocol=file,pipe --enable-demuxer=mov,matroska \
  --enable-decoder=h264,hevc,vp8,vp9,mjpeg,aac,opus,mp3,vorbis,flac,pcm_s16le,pcm_s24le,pcm_f32le \
  --enable-parser=h264,hevc,vp8,vp9,mjpeg,aac,opus,mpegaudio,vorbis,flac \
  --enable-encoder=mjpeg,pcm_s16le,h264_mf,aac --enable-mediafoundation \
  --enable-muxer=image2pipe,pcm_s16le,mp4,null --enable-bsf=aac_adtstoasc,h264_mp4toannexb \
  --enable-filter=scale,format,fps,aresample,aformat,transpose,hflip,vflip,setsar,trim,atrim,null,anull \
  --extra-cflags=-MT --extra-ldflags=-Brepro
make -j8 ffmpeg.exe ffprobe.exe
'@
    [System.IO.File]::WriteAllText((Join-Path $work 'build.sh'), $build.Replace([string][char]13, ''))
    & $bash --noprofile --norc build.sh
    if ($LASTEXITCODE) { throw 'FFmpeg build failed' }
    $config = Get-Content -Raw -LiteralPath 'build/config.h'
    if ($config -notmatch '#define CONFIG_GPL 0' -or $config -notmatch '#define CONFIG_NONFREE 0' -or $config -notmatch '#define CONFIG_NETWORK 0') { throw 'Unexpected FFmpeg configuration' }
    Copy-Item -LiteralPath 'build/ffmpeg.exe', 'build/ffprobe.exe', $archive, $PSCommandPath -Destination $out
    Copy-Item -LiteralPath 'ffmpeg-9.1/COPYING.LGPLv2.1' -Destination (Join-Path $out 'LICENSE.txt')
    @'
Alloy invokes unmodified FFmpeg 9.1 and FFprobe in separate processes to read user-selected recordings.
Copyright (c) the FFmpeg developers. Licensed under the GNU LGPL version 2.1 or later.
See LICENSE.txt and https://ffmpeg.org/. FFmpeg comes without warranty.
The exact source archive and build script are included here. To reproduce the build run
tools/build-media.ps1 in the Alloy repository with PowerShell 7, Git for Windows and the
Visual Studio 2022 x64 C++ tools. The configure flags are in the script. No source patches.
The tools can be replaced with compatible builds. Network input is disabled.
'@ | Set-Content -LiteralPath (Join-Path $out 'NOTICE.txt') -Encoding utf8NoBOM
    $sums = foreach ($file in $files) { "$((Get-FileHash -LiteralPath (Join-Path $out $file)).Hash)  $file" }
    $sums | Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii
    Test-MediaPackage
} finally { Pop-Location }
