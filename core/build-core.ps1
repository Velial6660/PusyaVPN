# Builds the FPTN VPN core (fptn-client-cli.exe) with the PusyaVPN patch
# and copies it, together with wintun.dll, into the Tauri app resources.
#
# Requirements (all on D:\dev): Build Tools for VS 2022, Python venv with
# conan + cmake (D:\dev\pyenv), NASM (D:\dev\nasm).

param(
  [string]$FptnTag = '0.4.6',
  [string]$Src = 'D:\dev\src\fptn'
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$dest = Join-Path $here '..\app\src-tauri\resources\core'
$vs = 'D:\dev\BuildTools'

$env:CONAN_HOME = 'D:\dev\conan'
$env:PATH = "D:\dev\pyenv\Scripts;D:\dev\nasm;$env:PATH"
$env:CMAKE_GENERATOR_INSTANCE = $vs

if (-not (Test-Path $Src)) {
  git clone --depth 1 --branch $FptnTag https://github.com/fptn-project/fptn.git $Src
}
Push-Location $Src
try {
  # Apply the PusyaVPN patch once (stdin control + status lines).
  if (-not (Select-String -Quiet -Path src\fptn-client\fptn-client-cli.cpp -Pattern 'PUSYA:CONNECTED')) {
    git apply (Join-Path $here 'fptn-pusya.patch')
    if ($LASTEXITCODE -ne 0) { throw 'patch failed' }
  }
  $ErrorActionPreference = 'Continue'   # native tools write progress to stderr

  if (-not (Test-Path "$env:CONAN_HOME\profiles\default")) { conan profile detect --force }

  conan install . --output-folder=build --build=missing `
    -s build_type=Release -s compiler.cppstd=17 `
    -c "tools.microsoft.msbuild:installation_path=$vs"
  if ($LASTEXITCODE -ne 0) { throw 'conan install failed' }

  Push-Location build
  $cmakeArgs = @('..', '-G', 'Visual Studio 17 2022', '-A', 'x64',
    "-DCMAKE_GENERATOR_INSTANCE=$vs", '-DCMAKE_TOOLCHAIN_FILE=conan_toolchain.cmake',
    '-DCMAKE_BUILD_TYPE=Release', "-DFPTN_VERSION=$FptnTag")
  & cmake @cmakeArgs
  if ($LASTEXITCODE -ne 0) { throw 'cmake configure failed' }
  cmake --build . --config Release --target fptn-client-cli -- /m
  if ($LASTEXITCODE -ne 0) { throw 'build failed' }
  Pop-Location

  New-Item -ItemType Directory -Force $dest | Out-Null
  $cli = Get-ChildItem build -Recurse -Filter fptn-client-cli.exe | Select-Object -First 1
  $tun = Get-ChildItem build -Recurse -Filter wintun.dll | Where-Object { $_.FullName -match 'amd64|x64|Release' } | Select-Object -First 1
  if (-not $tun) { $tun = Get-ChildItem build -Recurse -Filter wintun.dll | Select-Object -First 1 }
  Copy-Item $cli.FullName $dest -Force
  Copy-Item $tun.FullName $dest -Force
  $lic = Get-ChildItem build -Recurse -Filter LICENSE.txt | Where-Object { $_.FullName -match 'wintun' } | Select-Object -First 1
  if ($lic) { Copy-Item $lic.FullName (Join-Path $here '..\app\src-tauri\resources\licenses\Wintun-LICENSE.txt') -Force }
  Get-ChildItem $dest
}
finally { Pop-Location }
