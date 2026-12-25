param(
    [Parameter(Mandatory)]
    [ValidateSet('aarch64-pc-windows-msvc', 'x86_64-pc-windows-msvc')]
    [string]$Target
)

$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Only run this installation test on a fresh GitHub-hosted runner.'
}
$archive = Join-Path $env:RUNNER_TEMP 'Portable player'
$setup = (Resolve-Path -LiteralPath "dist/vibeEmu-windows-$Target-setup.exe").Path
Expand-Archive -LiteralPath "dist/vibeEmu-windows-$Target.zip" -DestinationPath $archive
$folder = Join-Path $env:LOCALAPPDATA 'Programs\vibeEmu'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'vibeEmu.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'vibeEmu.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\com.vibeemu.vibeemu_is1'
foreach ($path in $folder, $shortcut, $desktop, $key) {
    if (Test-Path -LiteralPath $path) { throw "Expected a clean runner at $path" }
}

function Invoke-PackageTest([string]$Program, [string]$Options) {
    $process = Start-Process -FilePath $Program -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- $Options" -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw "Failed to run $Program ($($process.ExitCode))" }
}

Invoke-PackageTest $setup ''
if (Test-Path -LiteralPath $desktop) { throw 'Desktop icon should be optional' }
if (-not (Test-Path -LiteralPath $shortcut)) { throw 'Missing Start menu shortcut' }
$exe = Join-Path $folder 'vibeEmu.exe'
$destination = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
if ($destination -ne $exe) { throw "Start menu points to $destination" }
foreach ($file in 'vibeEmu.exe', 'LICENSE', 'THIRD_PARTY_LICENSES.md') {
    $portable = Get-FileHash -LiteralPath (Join-Path $archive $file)
    $installed = Get-FileHash -LiteralPath (Join-Path $folder $file)
    if ($portable.Hash -ne $installed.Hash) { throw "Installed file differs from portable file $file" }
}
if ((Get-ItemProperty -LiteralPath $key).DisplayVersion -ne (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion) {
    throw 'Installed version differs from executable'
}

# A second install must reuse the folder and preserve unrelated files.
$marker = Join-Path $folder 'unrelated.txt'
Set-Content -LiteralPath $marker -Value 'keep'
Invoke-PackageTest $setup '/TASKS=desktopicon'
if (-not (Test-Path -LiteralPath $desktop)) { throw 'No requested desktop icon' }
Invoke-PackageTest (Join-Path $folder 'unins000.exe') ''
foreach ($path in $exe, $shortcut, $desktop, $key) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall left $path" }
}
if ((Get-Content -LiteralPath $marker) -ne 'keep') { throw 'Uninstall changed unrelated files' }
