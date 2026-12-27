# Ouvre et ferme la fenêtre bien des fois, puis transcrit un fichier fenêtre
# ouverte et fermée. Si l'app se fige, dit où chaque fil attend.
#
#   pwsh gel.ps1 <dossier de l'app> [fois]
param([Parameter(Mandatory)][string]$App, [int]$Times = 120)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path (Join-Path $App 'flash-stt.exe')).Path
$out = Join-Path $PSScriptRoot 'build/gel'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
$env:APPDATA = Join-Path $out 'donnees'
$home_ = Join-Path $env:APPDATA 'Flash STT'
New-Item -ItemType Directory -Force "$home_/models" | Out-Null

$voice = (Resolve-Path "$PSScriptRoot/../test-assets/test_dictation.wav").Path.Replace('\', '/')
$script = @('wait ready 30', 'sleep 1500')
$model = 'ggml-small.bin'
$kept = Join-Path $PSScriptRoot "build/modeles/$model"
if (Test-Path $kept) {
    New-Item -ItemType HardLink -Path "$home_/models/$model" -Target $kept | Out-Null
    $script += 'sleep 3000', "drop $voice", 'wait file 200', 'sleep 1500', 'close', 'wait closed 5', 'sleep 1500', "drop $voice", 'wait file 200', 'sleep 500', 'open', 'sleep 800'
}
$pages = 'home', 'history', 'sessions', 'models', 'settings'
for ($i = 0; $i -lt $Times; $i++) { $script += "page $($pages[$i % 5])", 'sleep 250', 'close', 'wait closed 5', 'sleep 200', 'open', 'sleep 300' }
$script += 'close', 'wait closed 5', 'quit'
'{"welcomed":true,"log_level":"debug","model_name":"' + $model + '"}' | Set-Content "$home_/settings.json"
$env:FLASH_SAFE = '1'
$env:FLASH_SCRIPT = Join-Path $out 'scenario.txt'
$script | Set-Content $env:FLASH_SCRIPT
$log = "$home_/logs/flashstt.log"

$run = Start-Process $exe -PassThru -WorkingDirectory $env:SystemRoot -RedirectStandardError (Join-Path $out 'erreurs.txt')
$size = 0; $still = 0; $frozen = $false
while (-not $run.WaitForExit(5000)) {
    $now = if (Test-Path $log) { (Get-Item $log).Length } else { 0 }
    # Une transcription se tait longtemps, un aller-retour de fenêtre jamais.
    if ($now -eq $size) { $still++ } else { $still = 0; $size = $now }
    if ($still -ge 24) { $frozen = $true; break }
}
if ($frozen) {
    Write-Output '::error::app figée'
    $cdb = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Debuggers\x64\cdb.exe" -ErrorAction SilentlyContinue
    if ($cdb) {
        $env:_NT_SYMBOL_PATH = "srv*$env:TEMP\sym*https://msdl.microsoft.com/download/symbols"
        & $cdb.FullName -pv -p $run.Id -c '~*kc 40; lm m flash*; ~*kb 12; q' 2>&1 | Tee-Object (Join-Path $out 'fils.txt') | Select-Object -First 400
    } else { 'cdb absent' }
    rundll32.exe C:\Windows\System32\comsvcs.dll, MiniDump $run.Id (Join-Path $out 'fige.dmp') full
    Start-Sleep 5
    $run.Kill()
}
Copy-Item $log (Join-Path $out 'gel.log')
Get-Content $log | Select-String 'transcri|chargé|EXPIR|ERROR' | Select-Object -First 30
Get-Content $log -Tail 8
"allers-retours : $((Select-String -Path $log -Pattern 'fenêtre fermée').Count)"
Remove-Item -Recurse -Force $env:APPDATA -ErrorAction SilentlyContinue
if ($frozen -or $run.ExitCode -ne 0) { "code $($run.ExitCode)"; exit 1 }
'tout est bon'
