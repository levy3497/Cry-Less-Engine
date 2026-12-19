# Windows, from the repository root. Both builds must support scene meshes.
param([Parameter(Mandatory)][string]$Before, [Parameter(Mandatory)][string]$After)
$ErrorActionPreference = 'Stop'
function Measure-SceneSession([string]$Binary, [int]$Faces) {
    $state = (Get-Content -Raw examples/scenes/pyramids.json | ConvertFrom-Json).state
    $face = @(@(0.1,0.2,0.3),@(1.1,0.2,0.3),@(0.1,1.2,0.3))
    $state.meshes[0].triangles = (,$face) * $Faces
    $create = @{schema=1;request_id='c';op='scene.create';project_id='demo';state=$state} |
        ConvertTo-Json -Depth 12 -Compress
    $release = '{"schema":1,"request_id":"r","op":"scene.release","project_id":"demo","scene_id":"twins"}'
    $proc = [System.Diagnostics.Process]::new()
    $proc.StartInfo = [System.Diagnostics.ProcessStartInfo]::new(
        (Resolve-Path $Binary).Path, 'session --project examples/projects/minimal --captures target/captures')
    $proc.StartInfo.UseShellExecute = $false
    $proc.StartInfo.RedirectStandardInput = $true
    $proc.StartInfo.RedirectStandardOutput = $true
    $proc.StartInfo.CreateNoWindow = $true
    $null = $proc.Start()
    try {
        $proc.StandardInput.WriteLine('{"schema":1,"request_id":"o","op":"project.open"}')
        if ($proc.StandardOutput.ReadLine() -notmatch '"ok":true') { throw 'open failed' }
        for ($i = -3; $i -lt 20; $i++) {
            if ($i -eq 0) { $timer = [System.Diagnostics.Stopwatch]::StartNew() }
            $proc.StandardInput.WriteLine($create)
            $reply = $proc.StandardOutput.ReadLine()
            if ($reply -notmatch '"ok":true') { throw 'create failed' }
            $releaseLine = $release
            if ($reply -match '"revision":"([a-z0-9-]+)"') {
                $releaseLine = $release.TrimEnd('}') + ',"expected_revision":"' + $Matches[1] + '"}'
            }
            $proc.StandardInput.WriteLine($releaseLine)
            if ($proc.StandardOutput.ReadLine() -notmatch '"ok":true') { throw 'release failed' }
        }
        $timer.Stop()
        $proc.Refresh()
        [pscustomobject]@{
            Binary=$Binary; Faces=$Faces; Bytes=[Text.Encoding]::UTF8.GetByteCount($reply)
            CycleMs=[Math]::Round($timer.Elapsed.TotalMilliseconds / 20, 4)
            PeakKiB=$proc.PeakWorkingSet64 / 1024
        }
    } finally {
        $proc.StandardInput.Close()
        if (!$proc.WaitForExit(5000)) { $proc.Kill() }
        $proc.Dispose()
    }
}
foreach ($faces in 1,500) {
    foreach ($round in 1..5) {
        $order = if ($round % 2) { $Before,$After } else { $After,$Before }
        foreach ($binary in $order) { Measure-SceneSession $binary $faces }
    }
}
