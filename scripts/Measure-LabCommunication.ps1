param(
    [Parameter(Mandatory=$true)][string]$LabExe,
    [Parameter(Mandatory=$true)][ValidatePattern('^[A-Za-z0-9][A-Za-z0-9_-]*$')][string]$RunName,
    [ValidateRange(2,100)][int]$Rings = 15,
    [ValidateRange(0,3600)][int]$SyncSeconds = 0,
    [string]$OutputRoot,
    [ValidateRange(15,600)][int]$RecoverySeconds = 80,
    [ValidateRange(0,2147483647)][int]$SyncBatch = 0,
    [switch]$SharedConnection
)
$ErrorActionPreference = 'Stop'
if ($SyncBatch -and !$SyncSeconds) { throw '-SyncBatch requires -SyncSeconds' }
$LabExe = (Resolve-Path -LiteralPath $LabExe).Path
Add-Type -AssemblyName System.Net.Http
Add-Type -AssemblyName Microsoft.VisualBasic
$memoryInfo = [Microsoft.VisualBasic.Devices.ComputerInfo]::new()
if (!$OutputRoot) { $OutputRoot = $PSScriptRoot }
$root = Join-Path ($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputRoot)) $RunName
[void](New-Item -ItemType Directory -Path $root)
$utf8 = [Text.UTF8Encoding]::new($false)
$trace = Join-Path $root 'lab-status.json'
$progress = Join-Path $root 'progress.jsonl'
$stdout = Join-Path $root 'stdout.log'
$stderrLog = Join-Path $root 'stderr.log'
$env:RUST_LOG = 'warn'
$clock = [Diagnostics.Stopwatch]::StartNew()
$client = [Net.Http.HttpClient]::new()
$client.Timeout = [TimeSpan]::FromSeconds(60)
$probeClient = [Net.Http.HttpClient]::new()
$probeClient.Timeout = [TimeSpan]::FromSeconds(15)
$process = $base = $null
$privatePeak = $cpuLast = $nextMemory = -1
$free = 32GB

function Note($data) {
    $data.at = [DateTime]::UtcNow.ToString('o')
    $data.seconds = [Math]::Round($clock.Elapsed.TotalSeconds, 2)
    [IO.File]::AppendAllText($progress, (($data | ConvertTo-Json -Compress -Depth 10) + [Environment]::NewLine), $utf8)
}
function Send($client, $method, $path, $value) {
    if ($method -eq 'GET') { return $client.GetAsync("$base$path") }
    $request = [Net.Http.HttpRequestMessage]::new([Net.Http.HttpMethod]::new($method), "$base$path")
    $request.Content = [Net.Http.StringContent]::new((ConvertTo-Json -InputObject $value -Depth 9 -Compress),$utf8,'application/json')
    $client.SendAsync($request)
}
function Read-Reply($task) {
    $response = $task.GetAwaiter().GetResult()
    try {
        $raw = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
        if (!$response.IsSuccessStatusCode) { throw "HTTP $([int]$response.StatusCode) $raw" }
        ConvertFrom-Json -InputObject $raw
    } finally {
        $response.Dispose()
    }
}
function Measure-Process {
    $process.Refresh()
    if ($process.HasExited) { throw "Lab exited ($($process.ExitCode))" }
    $script:cpuLast = $process.TotalProcessorTime.TotalSeconds
    $script:cpuAt = $clock.Elapsed.TotalSeconds
    $script:privateNow = $process.PrivateMemorySize64
    $script:workingNow = $process.WorkingSet64
    $script:privatePeak = [Math]::Max([long]$privatePeak, [long]$process.PrivateMemorySize64)
    $now = $clock.Elapsed.TotalSeconds
    if ($now -ge $nextMemory) {
        $script:free = $memoryInfo.AvailablePhysicalMemory
        $script:nextMemory = $now + 10
    }
    if ($privatePeak -ge 14GB -or $free -lt 8GB) { throw 'memory_guard' }
}
function Wait-Reply($task) {
    do {
        Measure-Process
        if (!$task.IsCompleted) { Start-Sleep -Milliseconds 300 }
    } until ($task.IsCompleted)
    Read-Reply $task
}
function Read-Journal($phase) {
    if (!(Test-Path -LiteralPath $trace)) { return }
    $meta = Get-Item -LiteralPath $trace -ErrorAction SilentlyContinue
    if (!$meta -or $meta.LastWriteTimeUtc.Ticks -eq $script:journalTime) { return }
    try {
        $data = Get-Content -Raw -Encoding UTF8 -LiteralPath $trace -ErrorAction Stop | ConvertFrom-Json
        $script:journalTime = $meta.LastWriteTimeUtc.Ticks
        $script:stateNodes = 0
        $script:stateLinks = 0
        foreach ($node in $data.nodes) {
            if ($node.running) { $script:stateNodes++ }
            $script:stateLinks += $node.links.Count
        }
        $script:stateSeq = $data.trace.last_seq
        $script:stateConnections = $data.open_sim_connections
        if ($phase -in @('quiet','api')) {
            if ($stateNodes -ne 10*$Rings -or $stateLinks -ne $expected) {
                $script:fullSamples = 0
                $script:fullSampleAt = -5
            } elseif ($cpuAt -ge $fullSampleAt + 5) {
                $script:fullSamples++
                $script:fullSampleAt = $cpuAt
                $script:maxFullSamples = [Math]::Max($maxFullSamples, $fullSamples)
            }
        }
        Note @{phase='journal'; window=$phase; cpu_sample_seconds=[Math]::Round($cpuAt,2); nodes=$stateNodes; links=$stateLinks; open_sim_connections=$stateConnections; trace_seq=$stateSeq; updated=$data.updated_at; cpu=[Math]::Round($cpuLast,2); private_mib=[Math]::Round($privateNow/1MB); working_set_mib=[Math]::Round($workingNow/1MB)}
    } catch {
        Note @{phase='journal_error'; window=$phase; error=$_.Exception.Message}
    }
}
function New-Tree($first, $last) {
    for ($ring = $first; $ring -le $last; $ring++) {
        for ($node = 1; $node -le 10; $node++) {
            $memberships = @("ring-$ring")
            if ($node -gt 6) {
                $child = 4 * ($ring-1) + 2 + (10-$node)
                if ($child -le $Rings) { $memberships += "ring-$child" }
            }
            @{id="r$ring-n$node"; rings=$memberships; capabilities=@(@{name='math.add'}, @{name='test.execute'}, @{name='system.echo'})}
        }
    }
}
function Measure-Api($phase, $path, $target) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $method = if ($target) { 'POST' } else { 'GET' }
    $payload = if ($target) { @{capability='math.add';input=@{a=19;b=23};target=$target} } else { $null }
    $entry = @{phase='probe'; window=$phase; path=$path; target=$target; ok=$false; started=[Math]::Round($clock.Elapsed.TotalSeconds,2)}
    $task = Send $probeClient $method $path $payload
    try {
        $reply = Read-Reply $task
        $entry.ok = !$target -or ($reply.ok.executed_by -eq $target -and $reply.ok.output.sum -eq 42)
        if ($target -and !$entry.ok) { 
            $entry.error_code = $reply.failed.error.code
            $entry.error = $reply | ConvertTo-Json -Depth 6 -Compress
        }
        if ($path -eq '/api/nodes') { $entry.nodes = $reply.Count }
    } catch {
        $entry.error = $_.Exception.Message
        if ($entry.error -eq 'memory_guard' -or $process.HasExited) { throw }
    }
    $entry.ms = [Math]::Round($watch.Elapsed.TotalMilliseconds)
    Measure-Process
    if ($target) { $script:lastInvokeOutcome = $entry }
    if ($phase -eq 'api') { $script:apiProbes += $entry }
    Note $entry
    return $entry.ok
}
function Observe-Window($label, $span, $paths) {
    Measure-Process
    $fromCpu = $cpuLast
    $from = $cpuAt
    $fromSeq = $stateSeq
    $pass = $fail = $pos = 0
    $next = $from
    while ($clock.Elapsed.TotalSeconds -lt $from + $span) {
        Measure-Process
        Read-Journal $label
        if ($paths.Count -gt 0 -and $clock.Elapsed.TotalSeconds -ge $next) {
            $uri = $paths[$pos % $paths.Count]
            if (Measure-Api $label $uri $null) { $pass++ } else { $fail++ }
            $pos++
            $next = $clock.Elapsed.TotalSeconds + 3
        }
        Start-Sleep -Milliseconds 500
    }
    Measure-Process
    Read-Journal $label
    $elapsed = $cpuAt - $from
    $record = @{phase='window'; window=$label; duration_seconds=[Math]::Round($elapsed,2); mean_cores=[Math]::Round(($cpuLast-$fromCpu)/$elapsed,2); nodes=$stateNodes; links=$stateLinks; open_sim_connections=$stateConnections; private_mib=[Math]::Round($privateNow/1MB); working_set_mib=[Math]::Round($workingNow/1MB); trace_events=[Math]::Max([long]0, [long]($stateSeq-$fromSeq)); probe_ok=$pass; probe_failed=$fail}
    Note $record
    return $record
}

$windows = @()
$apiProbes = $batches = @()
$stateNodes = $stateLinks = $stateSeq = $journalTime = 0
$stateConnections = $null
$fullSamples = $maxFullSamples = 0
$fullSampleAt = -5
$expected = 110*$Rings-20
$target = "r$Rings-n1"
$parent = [Math]::Floor(($Rings-2)/4)+1
$bridge = "r$parent-n$(10-(($Rings-2)%4))"
$rootRing = "ring-$parent"
$leafRing = "ring-$Rings"
$sourceInvoke = '/api/nodes/r1-n1/invoke'
$preInvoke = $cutLinkSeen = $cutInvokeFailed = $restored = $allLinksRestored = $false
$lastInvokeOutcome = $cutOutcome = $fullRestoreAfter = $recovery = $cutAfter = $readyAfter = $null
$result = 'measurements_complete'
$detail = $null
try {
    $labArgs = @('--no-tailscale','--port','0','--state-dir',('"' + $root + '"'))
    if ($SyncSeconds) { $labArgs += @('--dissemination','anti-entropy','--sync-interval-ms',(1000*$SyncSeconds)) }
    if ($SyncBatch) { $labArgs += @('--sync-batch',$SyncBatch) }
    if ($SharedConnection) { $labArgs += '--shared-connection' }
    else { $labArgs += '--separate-connections' }
    $process = Start-Process -FilePath $LabExe -WorkingDirectory $root -WindowStyle Hidden -PassThru -ArgumentList $labArgs -RedirectStandardOutput $stdout -RedirectStandardError $stderrLog
    $hostCores = [Environment]::ProcessorCount
    $sha = (Get-FileHash -LiteralPath $LabExe -Algorithm SHA256).Hash
    Note @{phase='start'; pid=$process.Id; log_cores=$hostCores; rings=$Rings; sync_seconds=$SyncSeconds; sync_batch=$SyncBatch; shared_connection=[bool]$SharedConnection; sha256=$sha; expected=$expected; bridge=$bridge; target=$target}
    do {
        Measure-Process
        $head = Get-Content -LiteralPath $stdout -TotalCount 3 -ErrorAction SilentlyContinue
        $match = [regex]::Match(($head -join ' '),'http://127\.0\.0\.1:\d+')
        if ($clock.Elapsed.TotalSeconds -gt 30) { throw 'Lab did not publish a loopback endpoint' }
        if (!$match.Success) { Start-Sleep -Milliseconds 300 }
    } until ($match.Success)
    $base = $match.Value
    $info = Wait-Reply (Send $client GET '/api/info' $null)
    if ($info.version -ne '0.0.5') { throw "Unexpected Lab version $($info.version)" }
    if ($SyncSeconds -and ($info.dissemination.mode -ne 'anti_entropy' -or $info.dissemination.sync_interval_ms -ne 1000*$SyncSeconds)) {
        throw "Unexpected Lab dissemination configuration"
    }
    if ($SyncBatch -and $info.dissemination.sync_batch -ne $SyncBatch) { throw 'Unexpected Lab sync batch size' }
    if ([bool]$info.shared_connection -ne [bool]$SharedConnection) { throw 'Unexpected shared connection mode' }
    Note @{phase='lab_info'; version=$info.version; dissemination=$info.dissemination}
    for ($first = 1; $first -le $Rings; $first += 5) {
        $last = [Math]::Min($first + 4, $Rings)
        $shortExpected = 110*$last-20
        $born = $clock.Elapsed.TotalSeconds
        Note @{phase='batch_start'; first_ring=$first; last_ring=$last; expected_links=$shortExpected}
        $batch = @{phase='batch_added'; last_ring=$last; created=$false; ready=$false}
        $batches += $batch
        try {
            $reply = Wait-Reply (Send $client POST '/api/nodes' @(New-Tree $first $last))
            if ($reply.failed) { throw "Node creation failed: $($reply.failed[0] | ConvertTo-Json -Compress)" }
            $batch.created = $true
        } finally {
            $batch.submit_seconds = [Math]::Round($clock.Elapsed.TotalSeconds-$born,2)
            Note $batch
        }
        $until = $clock.Elapsed.TotalSeconds + 25
        while ($clock.Elapsed.TotalSeconds -lt $until) {
            Measure-Process
            Read-Journal 'convergence'
            if ($stateNodes -eq 10*$last -and $stateLinks -eq $shortExpected) {
                $batch.ready = $true
                $batch.ready_seconds = [Math]::Round($clock.Elapsed.TotalSeconds-$born,2)
                if ($last -eq $Rings) { $readyAfter = $batch.ready_seconds }
                Note @{phase='batch_links_complete'; last_ring=$last; since_submit_seconds=$batch.ready_seconds; open_sim_connections=$stateConnections}
                break
            }
            Start-Sleep -Milliseconds 750
        }
    }
    $windows += Observe-Window 'quiet' 24 @()
    $windows += Observe-Window 'api' 35 @('/api/info','/api/topology','/api/nodes')
    for ($tryInvoke = 0; $tryInvoke -lt 3 -and !$preInvoke; $tryInvoke++) {
        $preInvoke = Measure-Api 'before_cut' $sourceInvoke $target
        if (!$preInvoke -and $tryInvoke -lt 2) { Start-Sleep -Seconds 2 }
    }
    if ($preInvoke) {
        $cutStart = $clock.Elapsed.TotalSeconds
        try {
            $null = Wait-Reply (Send $client PUT "/api/nodes/$bridge/rings" @($rootRing))
            Note @{phase='cut'; bridge=$bridge; removed=$leafRing}
            $cutUntil = $clock.Elapsed.TotalSeconds + 25
            while ($clock.Elapsed.TotalSeconds -lt $cutUntil) {
                Measure-Process
                Read-Journal 'cut'
                if ($stateNodes -eq 10*$Rings -and $stateLinks -eq $expected - 20) {
                    $cutLinkSeen = $true
                    $cutAfter = [Math]::Round($clock.Elapsed.TotalSeconds-$cutStart,2)
                    break
                }
                Start-Sleep -Milliseconds 650
            }
            $null = Measure-Api 'after_cut' $sourceInvoke $target
            $cutOutcome = $lastInvokeOutcome
            $cutInvokeFailed = !$cutOutcome.ok -and $null -ne $cutOutcome.error_code
        } finally {
            $restore = $clock.Elapsed.TotalSeconds
            $null = Wait-Reply (Send $client PUT "/api/nodes/$bridge/rings" @($rootRing,$leafRing))
            Note @{phase='reconnect'; bridge=$bridge; restored=$leafRing}
        }
        $limit = $restore + $RecoverySeconds
        do {
            Measure-Process
            Read-Journal 'recover'
            $restored = Measure-Api 'recover' $sourceInvoke $target
            if (!$restored) { Start-Sleep -Seconds 3 }
        } until ($restored -or $clock.Elapsed.TotalSeconds -ge $limit)
        if ($restored) { $recovery = [Math]::Round($clock.Elapsed.TotalSeconds-$restore,2) }
        while ($clock.Elapsed.TotalSeconds -lt $limit) {
            Measure-Process
            Read-Journal 'full_recovery'
            if ($stateNodes -eq 10*$Rings -and $stateLinks -eq $expected) {
                $allLinksRestored = $true
                $fullRestoreAfter = [Math]::Round($clock.Elapsed.TotalSeconds-$restore,2)
                break
            }
            Start-Sleep -Milliseconds 650
        }
    }
} catch {
    $result = 'runner_error'
    $detail = ($_ | Out-String).Trim()
    Read-Journal 'end_on_error'
} finally {
    if ($process -and !$process.HasExited) {
        $process.Kill()
        [void]$process.WaitForExit(10000)
    }
    $clock.Stop()
    $client.Dispose()
    $probeClient.Dispose()
}
$counts = @{queue_full=0; heartbeat_timeout=0; sync_failed=0; handshake_timeout=0}
foreach ($path in @($stdout,$stderrLog)) {
    if (!(Test-Path -LiteralPath $path)) { continue }
    foreach ($line in [IO.File]::ReadLines($path)) {
        if ($line.Contains('outbound queue full')) { $counts.queue_full++ }
        if ($line.Contains('heartbeat failed')) { $counts.heartbeat_timeout++ }
        if ($line.Contains('adverts.sync failed')) { $counts.sync_failed++ }
        if ($line -match 'handshake with .* timed out|inbound handshake timed out') { $counts.handshake_timeout++ }
    }
}
$report = @{
    phase = 'complete'
    result = $result
    detail = $detail
    rings = $Rings
    target = $target
    bridge = $bridge
    sync_seconds = $SyncSeconds
    sync_batch = $SyncBatch
    shared_connection = [bool]$SharedConnection
    sha256 = $sha
    duration_seconds = [Math]::Round($clock.Elapsed.TotalSeconds, 2)
    expected_links = $expected
    last_journal_nodes = $stateNodes
    last_journal_links = $stateLinks
    last_journal_open_sim_connections = $stateConnections
    last_trace_seq = $stateSeq
    final_batch_links_at_seconds = $readyAfter
    windows = $windows
    batches = $batches
    api_probes = $apiProbes
    full_link_samples = $maxFullSamples
    invoke_before_cut = $preInvoke
    cut_expected_links_seen = $cutLinkSeen
    cut_seen_after_seconds = $cutAfter
    invoke_lost_after_cut = $cutInvokeFailed
    cut_routed_error = $cutOutcome.error_code
    invoke_restored = $restored
    restore_invoke_seconds = $recovery
    restored_expected_links_seen = $allLinksRestored
    restore_all_links_seconds = $fullRestoreAfter
    cpu_seconds = [Math]::Round($cpuLast, 2)
    peak_private_mib = [Math]::Round($privatePeak / 1MB)
    warnings = $counts
}
Note $report
[IO.File]::WriteAllText((Join-Path $root 'result.json'), (ConvertTo-Json -InputObject $report -Depth 10), $utf8)
