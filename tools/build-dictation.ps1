# Windows x64 maintainer task. Neither installation nor first use runs this script.
[CmdletBinding()]
param([switch]$VerifyOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$resources = Join-Path $root 'src-tauri\resources\dictation'
$fixture = Join-Path $root 'src-tauri\tests\fixtures\dictation.wav'
$work = Join-Path $root 'target\dictation'
$engine = '96ec4d9823e9d0211944172da35f9f29134af990' # whisper.cpp v1.9.6
$revision = '5359861c739e955e79d9a303bcbc70fb988958b1'
$model = 'ggml-base.en-q8_0.bin'
$modelHash = 'A4D4A0768075E13CFD7E19DF3AE2DBC4A68D37D36A7DAD45E8410C9A34F8C87E'
$detector = 'ggml-silero-v6.2.0.bin'
$detectorHash = '2AA269B785EEB53A82983A20501DDF7C1D9C48E33AB63A41391AC6C9F7FB6987'
$fixtureHash = '59DFB9A4ACB36FE2A2AFFC14BACBEE2920FF435CB13CC314A08C13F66BA7860E'
$helpers = 'whisper-avx2.exe', 'whisper-x64.exe'

function Assert-DictationHash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "Unexpected SHA-256 for $Path"
    }
}

function Get-DictationSource([string]$Url, [string]$Path, [string]$Hash) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Path
    }
    Assert-DictationHash $Path $Hash
}

function Test-DictationPackage {
    Assert-DictationHash (Join-Path $resources $model) $modelHash
    Assert-DictationHash (Join-Path $resources $detector) $detectorHash
    Assert-DictationHash $fixture $fixtureHash
    $rows = Get-Content -LiteralPath (Join-Path $resources 'SHA256SUMS.txt')
    if ($rows -notcontains "$modelHash  $model") { throw "Model checksum missing from the package" }
    if ($rows -notcontains "$detectorHash  $detector") { throw "Voice detector checksum missing from the package" }
    foreach ($helper in $helpers) {
        $line = $rows | Where-Object { $_.EndsWith("  $helper") }
        if (-not $line) { throw "No recorded hash for $helper" }
        Assert-DictationHash (Join-Path $resources $helper) $line.Substring(0, 64)
    }
    foreach ($notice in 'LICENSE-Apache-2.0.txt','LICENSE-whisper.cpp.txt','LICENSE-Whisper.txt','LICENSE-Silero.txt','NOTICE.txt') {
        if (-not (Test-Path -PathType Leaf -LiteralPath (Join-Path $resources $notice))) {
            throw "Missing $notice"
        }
    }
    Write-Output 'Verified offline dictation package and test fixture.'
}

if ($VerifyOnly) {
    Test-DictationPackage
    return
}

$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$cmake = & $vswhere -version '[17.0,18.0)' -latest -products '*' -find '**\cmake.exe' | Select-Object -First 1
$dumpbin = & $vswhere -version '[17.0,18.0)' -latest -products '*' -find '**\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
if (-not $cmake -or -not $dumpbin) { throw 'Visual Studio 2022 C++ tools with CMake are required.' }

New-Item -ItemType Directory -Force -Path $work, $resources, (Split-Path -Parent $fixture) | Out-Null
$archive = Join-Path $work 'whisper.zip'
Get-DictationSource "https://codeload.github.com/ggml-org/whisper.cpp/zip/$engine" $archive 'B11E0931FC90E3186C196F2FB3845A8018A8335DB8E31FD03C559ADB2BBCE084'
$weights = Join-Path $work $model
Get-DictationSource "https://huggingface.co/ggerganov/whisper.cpp/resolve/$revision/$model" $weights $modelHash
$voice = Join-Path $work $detector
Get-DictationSource "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/$detector" $voice $detectorHash

# Give each build its own clean source tree. No git metadata from the parent project.
$stage = Join-Path $work ([Guid]::NewGuid().ToString('N').Substring(0,8))
Expand-Archive -LiteralPath $archive -DestinationPath $stage
$source = Join-Path $stage "whisper.cpp-$engine"
# Keep __FILE__ and the PE timestamp independent of the build location and time.
$stable = '/experimental:deterministic "/pathmap:' + $stage + '=."'
Assert-DictationHash (Join-Path $source 'samples\jfk.wav') $fixtureHash
foreach ($tag in 'avx2','x64') {
    $avx = if ($tag -eq 'avx2') { 'ON' } else { 'OFF' }
    $output = Join-Path $stage $tag
    $flags = @(
        '-G','Visual Studio 17 2022','-A','x64','-S',$source,'-B',$output,
        '-DWHISPER_BUILD_IS_DEV=OFF','-DWHISPER_BUILD_TESTS=OFF','-DWHISPER_BUILD_SERVER=OFF',
        '-DWHISPER_CURL=OFF','-DBUILD_SHARED_LIBS=OFF','-DGGML_NATIVE=OFF','-DGGML_OPENMP=OFF',
        '-DGGML_CCACHE=OFF','-DGGML_BMI2=OFF',"-DGGML_SSE42=$avx","-DGGML_AVX=$avx","-DGGML_AVX2=$avx",
        '-DCMAKE_POLICY_DEFAULT_CMP0091=NEW','-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
        "-DCMAKE_C_FLAGS_INIT=$stable","-DCMAKE_CXX_FLAGS_INIT=$stable",
        '-DCMAKE_DISABLE_FIND_PACKAGE_Git=ON','-DGIT_EXECUTABLE=OFF','-DGIT_EXE=OFF',
        "-DWHISPER_BUILD_COMMIT=$engine","-DGGML_BUILD_COMMIT=$engine",'-DCMAKE_EXE_LINKER_FLAGS=/Brepro'
    )
    & $cmake @flags
    if ($LASTEXITCODE) { throw "CMake configure failed for $tag" }
    $config = Get-Content -LiteralPath (Join-Path $output 'CMakeCache.txt')
    if ($config -notcontains "GGML_AVX2:BOOL=$avx") { throw "Wrong CPU flags for $tag" }
    & $cmake --build $output --target whisper-cli --config Release --parallel 4
    if ($LASTEXITCODE) { throw "CMake build failed for $tag" }
    $exe = Join-Path $output 'bin\Release\whisper-cli.exe'
    $dump = & $dumpbin /dependents $exe
    if ($LASTEXITCODE) { throw "Failed to verify linked libraries for $tag" }
    $deps = $dump | Where-Object { $_ -match '\.dll\s*$' } | ForEach-Object { $_.Trim() }
    if (-not $deps -or ($deps | Where-Object { $_ -notin 'KERNEL32.dll','ADVAPI32.dll' })) {
        throw "Unexpected helper dependencies for $tag - $deps"
    }
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage "whisper-$tag.exe")
}

Copy-Item -LiteralPath $weights -Destination $resources
Copy-Item -LiteralPath $voice -Destination $resources
Copy-Item -LiteralPath (Join-Path $source 'samples\jfk.wav') -Destination $fixture
Copy-Item -LiteralPath (Join-Path $source 'LICENSE') -Destination (Join-Path $resources 'LICENSE-whisper.cpp.txt')
$manifest = foreach ($helper in $helpers) {
    $path = Join-Path $stage $helper
    Copy-Item -LiteralPath $path -Destination $resources
    "$((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash)  $helper"
}
Set-Content -Encoding ascii -LiteralPath (Join-Path $resources 'SHA256SUMS.txt') -Value (@("$modelHash  $model","$detectorHash  $detector") + $manifest)
Test-DictationPackage
