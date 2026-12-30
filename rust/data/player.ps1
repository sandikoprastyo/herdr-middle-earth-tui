# Loops the track named in music.json. Pauses while no Herdr window is attached,
# quits when the music is switched off or Herdr stops.
param([Parameter(Mandatory)][string]$Data)

$created = $false
$lock = New-Object System.Threading.Mutex($true, 'Local\middle-earth-music', [ref]$created)
if (-not $created) { exit }

Add-Type -AssemblyName PresentationCore, WindowsBase
$player = New-Object System.Windows.Media.MediaPlayer
$current = ''
$attached = $true
$tick = 0

while ($true) {
    try { $state = Get-Content -Raw -Encoding UTF8 (Join-Path $Data 'music.json') | ConvertFrom-Json }
    catch { Start-Sleep -Milliseconds 300; continue }  # caught mid-write
    if (-not $state.on) { break }

    # Every 10 s: a client is a herdr.exe started without a subcommand.
    if ($tick % 33 -eq 0) {
        $herdr = @(Get-CimInstance Win32_Process | Where-Object Name -eq 'herdr.exe')
        if (-not $herdr) { break }
        $attached = [bool]($herdr | Where-Object CommandLine -match 'herdr(\.exe)?"?\s*(--\S+(\s+[^-\s]\S*)?\s*)*$')
    }
    $tick++

    if ($state.track -ne $current) {
        $current = $state.track
        $player.Open([uri](Join-Path (Join-Path $Data 'music') $current))
    }
    $player.Volume = $state.volume / 100
    if (-not $attached) { $player.Pause() }
    else {
        if ($player.NaturalDuration.HasTimeSpan -and $player.Position -ge $player.NaturalDuration.TimeSpan) {
            $player.Position = [TimeSpan]::Zero
        }
        $player.Play()
    }
    # Let the player process its events; a console script has no message loop of its own.
    $frame = New-Object System.Windows.Threading.DispatcherFrame
    $null = [System.Windows.Threading.Dispatcher]::CurrentDispatcher.BeginInvoke(
        [System.Windows.Threading.DispatcherPriority]::Background, [Action] { $frame.Continue = $false })
    [System.Windows.Threading.Dispatcher]::PushFrame($frame)
    Start-Sleep -Milliseconds 300
}
$player.Close()
