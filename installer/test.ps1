# Installs, updates and removes Layerkey for real, so it only runs on GitHub's computers.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This test changes the computer it runs on. It is only for GitHub.' }

$setup = "$PWD\target\installer\Layerkey-Setup.exe"
$app = "$env:ProgramFiles\Layerkey"
$data = "$env:APPDATA\Layerkey"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$menu = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Layerkey.lnk"
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

function Check($what, $ok) { if (-not $ok) { throw "FAILED: $what" }; Write-Host "ok: $what" }
function Wait-For($what, $test) {
    for ($i = 0; $i -lt 300 -and -not (& $test); $i++) { Start-Sleep -Milliseconds 100 }
    Check $what (& $test)
}
# Not -Wait: that also waits for Layerkey, which the installer starts.
function Install {
    $process = Start-Process $setup $quiet -PassThru
    $null = $process.Handle
    if (-not $process.WaitForExit(60000)) { throw 'FAILED: the installer never ended' }
    $process.ExitCode
}
function Uninstall($more) { Start-Process "$app\unins000.exe" ($quiet + @($more | Where-Object { $_ })) }
function Engine { Get-Process layerkey -ErrorAction Ignore }
function Editor { Get-Process layerkey-editor -ErrorAction Ignore }
function Startup { (Get-Item $run).GetValue('Layerkey') }

Check 'the first install works' ((Install) -eq 0)
Wait-For 'the engine runs from Program Files' { (Engine).Path -eq "$app\layerkey.exe" }
Check 'the menu entry is there' (Test-Path $menu)
Check 'the licenses are there' ((Get-Item "$app\licenses.txt").Length -gt 10000)
Wait-For 'it starts with Windows' { (Startup) -eq "`"$app\layerkey.exe`"" }
$write = [Security.AccessControl.FileSystemRights]'WriteData, AppendData, Delete, ChangePermissions, TakeOwnership'
$trusted = 'S-1-5-18', 'S-1-5-32-544', 'S-1-3-0', 'S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464'
foreach ($path in $app, "$app\layerkey.exe", "$app\layerkey-editor.exe") {
    $others = (Get-Acl $path).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) |
        Where-Object { $_.AccessControlType -eq 'Allow' -and $_.IdentityReference.Value -notin $trusted -and ($_.FileSystemRights -band $write) }
    Check "only administrators can change $path" (-not $others)
}

# An update while everything is open.
Wait-For 'the engine made the first profile' { Test-Path "$data\profiles\*.json" }
Start-Process "$app\layerkey.exe"
Wait-For 'a second start opens the editor' { (Editor).MainWindowHandle }
Remove-ItemProperty $run Layerkey
$old = (Engine).Id
$before = (Get-ChildItem $data -Recurse -File | Get-FileHash).Hash -join ' '
Check 'the update works' ((Install) -eq 0)
Wait-For 'the new engine runs' { (Engine) -and (Engine).Id -ne $old }
Check 'the editor was closed' (-not (Editor))
Check 'the profiles are the same' (((Get-ChildItem $data -Recurse -File | Get-FileHash).Hash -join ' ') -eq $before)
Start-Sleep 1
Check 'an update does not turn the start with Windows back on' (-not (Startup))

# A program that can't be written to is what one that doesn't close looks like.
$lock = [IO.File]::Open("$app\layerkey-editor.exe", 'Open', 'Read', 'Read')
Check 'the installer stops when Layerkey does not close' ((Install) -ne 0)
Uninstall
Wait-For 'the uninstaller ends' { -not (Get-Process '_unins*', 'unins000*', '_iu*' -ErrorAction Ignore) }
Check 'the uninstaller stops too' ((Test-Path "$app\layerkey.exe") -and (Test-Path "$app\unins000.exe") -and (Test-Path $menu))
$lock.Close()
Wait-For 'the engine is closed' { -not (Engine) }

# The tray, the editor and real keys, with the installed programs.
$env:LAYERKEY_EXE = "$app\layerkey.exe"
cargo test -p layerkey --test app --release --locked -- --ignored --nocapture
Check 'the installed programs work together' ($LASTEXITCODE -eq 0)

Start-Process "$app\layerkey.exe" '--start-with-windows'
Wait-For 'the engine runs and starts with Windows' { (Engine) -and (Startup) }
Set-Content "$app\mine.txt" 'not from the installer'
Uninstall
Wait-For 'the uninstaller removes itself' { -not (Test-Path "$app\unins000.exe") }
Check 'the engine was closed' (-not (Engine))
Check 'the programs are gone' (-not (Test-Path "$app\*.exe"))
Check 'the menu entry is gone' (-not (Test-Path $menu))
Check 'it no longer starts with Windows' (-not (Startup))
Check 'files of others stay' (Test-Path "$app\mine.txt")
Check 'the profiles stay' (Test-Path "$data\profiles\*.json")

# Deleting the profiles too, but nothing that a link in their folder leads to.
Check 'installing again works' ((Install) -eq 0)
Wait-For 'the engine runs again' { Engine }
$elsewhere = New-Item -ItemType Directory "$env:RUNNER_TEMP\elsewhere"
Set-Content "$elsewhere\keep.json" '{}'
$null = New-Item -ItemType Junction "$data\profiles\link" -Target $elsewhere
Set-ItemProperty $run Layerkey '"C:\Other\layerkey.exe"'
Uninstall '/deleteprofiles=yes'
Wait-For 'the profiles are deleted' { -not (Test-Path $data) }
Check 'what a link leads to stays' (Test-Path "$elsewhere\keep.json")
Check 'the start of another program stays' ((Startup) -eq '"C:\Other\layerkey.exe"')
