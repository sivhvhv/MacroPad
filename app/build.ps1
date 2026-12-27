# Baut die App. Voraussetzung: Rust von https://rustup.rs mit der Toolchain
# stable-x86_64-pc-windows-gnu und einmalig: rustup component add llvm-tools
# Aufruf: powershell -ExecutionPolicy Bypass -File build.ps1 [test|run|build ...]
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Cargo = @('build', '--release'))
if (Test-Path "$env:USERPROFILE\.cargo\bin") { $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path" }

# Zum Linken braucht Rust ein "dlltool". llvm-ar übernimmt das unter diesem Namen.
$tools = "$PSScriptRoot\target\tools"
if (-not (Test-Path "$tools\dlltool.exe")) {
    New-Item -ItemType Directory -Force $tools | Out-Null
    Copy-Item "$(& rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin\llvm-ar.exe" "$tools\dlltool.exe" -ErrorAction Stop
}
$env:Path = "$tools;$env:Path"
Push-Location $PSScriptRoot
try { & cargo $Cargo } finally { Pop-Location }
$code = $LASTEXITCODE
if ($code -eq 0 -and $Cargo -contains '--release') {
    Copy-Item "$PSScriptRoot\target\release\macropad.exe" "$PSScriptRoot\..\MacroPad.exe" -ErrorAction Stop
}
exit $code
