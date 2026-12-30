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

# Start from the last public preview on both architectures. Keep this
# fixture pinned so a later stable installer still exercises the migration.
$previous = Join-Path $env:RUNNER_TEMP 'previous-setup.exe'
$digest = @{
    'aarch64-pc-windows-msvc' = 'c3c597b2f113bdcc258ee15d979e4a6ec51363fe6369ff238c929dcc996be783'
    'x86_64-pc-windows-msvc' = 'b67b592092e331c4b554d61bdf30c1f43e7a3e56644e39556e6d7c9a8db0f934'
}
$release = 'https://github.com/vulcandth/vibeEmu/releases/download/app-v0.0.1-preview.6'
Invoke-WebRequest -Uri "$release/vibeEmu-windows-$Target-setup.exe" -OutFile $previous -MaximumRetryCount 3
if ((Get-FileHash -LiteralPath $previous).Hash -ne $digest[$Target]) { throw 'Unexpected preview installer' }
Invoke-PackageTest $previous ''
if ((Get-ItemProperty -LiteralPath $key).DisplayVersion -ne '0.0.1-preview.6') { throw 'Missing Preview 6' }
$profileDir = Join-Path $env:APPDATA 'vibeemu'
New-Item -ItemType Directory -Force -Path $profileDir | Out-Null
$preferences = Join-Path $profileDir 'ui.toml'
Set-Content -LiteralPath $preferences -Value 'pinned_roms = ["Cloudrise.gb"]'
$before = (Get-FileHash -LiteralPath $preferences).Hash

Invoke-PackageTest $setup ''
if ((Get-FileHash -LiteralPath $preferences).Hash -ne $before) { throw 'Upgrade changed player settings' }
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

$demo = (Resolve-Path -LiteralPath 'examples/cloudrise/Cloudrise.gb').Path
$player = Start-Process -FilePath $exe -ArgumentList "`"$demo`" --headless --frames 240" -WindowStyle Hidden -PassThru -Wait
if ($player.ExitCode -ne 0) { throw "Installed player failed to run the demo ($($player.ExitCode))" }

# Reinstall into the same folder and preserve unrelated files.
$marker = Join-Path $folder 'unrelated.txt'
Set-Content -LiteralPath $marker -Value 'keep'
Invoke-PackageTest $setup '/TASKS=desktopicon'
if (-not (Test-Path -LiteralPath $desktop)) { throw 'No requested desktop icon' }
Invoke-PackageTest (Join-Path $folder 'unins000.exe') ''
foreach ($path in $exe, $shortcut, $desktop, $key) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall left $path" }
}
if ((Get-Content -LiteralPath $marker) -ne 'keep') { throw 'Uninstall changed unrelated files' }
if ((Get-FileHash -LiteralPath $preferences).Hash -ne $before) { throw 'Uninstall changed player settings' }
