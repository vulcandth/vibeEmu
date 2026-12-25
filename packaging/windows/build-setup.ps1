param(
    [Parameter(Mandatory)]
    [ValidateSet('aarch64-pc-windows-msvc', 'x86_64-pc-windows-msvc')]
    [string]$Target
)

$ErrorActionPreference = 'Stop'
# The GitHub runner image does not guarantee a particular Inno Setup version.
# Pin the vendor's release digest and keep the compiler on the runner.
$tool = Join-Path $env:RUNNER_TEMP 'innosetup-7.1.1-x64.exe'
$compiler = Join-Path $env:RUNNER_TEMP 'Inno Setup'
Invoke-WebRequest -Uri "https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe" -OutFile $tool
if ((Get-FileHash -LiteralPath $tool -Algorithm SHA256).Hash -ne '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0') {
    throw 'Unexpected Inno Setup download'
}
$install = Start-Process -FilePath $tool -ArgumentList "/VERYSILENT /SP- /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /DIR=`"$compiler`"" -WindowStyle Hidden -PassThru -Wait
if ($install.ExitCode -ne 0) { throw "Could not install Inno Setup ($($install.ExitCode))" }
& (Join-Path $compiler 'ISCC.exe') "/DTarget=$Target" "/DAppVersion=$env:VIBEEMU_APP_VERSION" "/DVersionNumber=$env:VIBEEMU_VERSION_NUMBER" "$PSScriptRoot\vibeEmu.iss"
if ($LASTEXITCODE) { throw 'Could not compile Windows installer' }
