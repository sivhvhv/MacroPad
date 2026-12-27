# Copies the firmware from firmware\ into the ready-made packages.
# Run after every change: powershell -ExecutionPolicy Bypass -File boards\update.ps1
$ErrorActionPreference = 'Stop'
$firmware = Join-Path $PSScriptRoot '..\firmware'
foreach ($board in 'raspberry-pi-pico', 'esp32-s2-s3') {
    $to = "$PSScriptRoot\$board\CIRCUITPY"
    New-Item -ItemType Directory -Force $to | Out-Null
    Copy-Item "$firmware\circuitpython\*" $to -Recurse -Force
}
foreach ($board in 'arduino-leonardo-micro', 'arduino-uno-nano-mega', 'esp32') {
    $to = "$PSScriptRoot\$board\MacroPad"
    New-Item -ItemType Directory -Force $to | Out-Null
    Copy-Item "$firmware\arduino\MacroPad\MacroPad.ino" $to -Force
}