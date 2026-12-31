#Requires -Version 5.1

$ErrorActionPreference = 'Stop'
$repoRoot = Join-Path $HOME 'mammouthCode\serveur_api_agentCOM_andDB'
$serverPath = Join-Path $repoRoot 'target\release\agent_comms_api.exe'
$trayScript = Join-Path $repoRoot 'scripts\intercom-tray.ps1'
$logsPath = Join-Path $repoRoot 'logs'
$healthUri = 'http://127.0.0.1:10240/health'

$envPath = Join-Path $repoRoot '.env'
if (Test-Path -LiteralPath $envPath) {
    $listenLine = Get-Content -LiteralPath $envPath | Where-Object { $_ -match '^LISTEN_ADDR=' } | Select-Object -First 1
    if ($listenLine) {
        $address = $listenLine.Substring('LISTEN_ADDR='.Length).Trim().Trim('"', "'")
        if ($address -match '^\[(.+)\]:(\d+)$') {
            $listenHost = $Matches[1]
            $listenPort = $Matches[2]
        } elseif ($address -match '^([^:]+):(\d+)$') {
            $listenHost = $Matches[1]
            $listenPort = $Matches[2]
        }
        if ($listenHost -and $listenPort) {
            if ($listenHost -in @('0.0.0.0', '::')) { $listenHost = '127.0.0.1' }
            $healthUri = "http://${listenHost}:${listenPort}/health"
        }
    }
}

function Test-IntercomHealth {
    $response = $null
    try {
        $request = [System.Net.WebRequest]::Create($healthUri)
        $request.Method = 'GET'
        $request.Timeout = 1000
        $response = $request.GetResponse()
        return ([int]$response.StatusCode -eq 200)
    } catch {
        return $false
    } finally {
        if ($response) { $response.Close() }
    }
}

function Get-IntercomProcess {
    try {
        $expected = [System.IO.Path]::GetFullPath($serverPath)
        foreach ($candidate in Get-CimInstance Win32_Process -Filter "Name='agent_comms_api.exe'") {
            if ($candidate.ExecutablePath -and [System.IO.Path]::GetFullPath($candidate.ExecutablePath) -eq $expected) {
                return Get-Process -Id $candidate.ProcessId -ErrorAction SilentlyContinue
            }
        }
    } catch { }
    return $null
}

if (-not (Test-Path -LiteralPath $serverPath)) { exit 1 }
New-Item -ItemType Directory -Path $logsPath -Force | Out-Null

for ($attempt = 1; $attempt -le 6; $attempt++) {
    if (Test-IntercomHealth) { break }
    $running = Get-IntercomProcess
    if ($running) {
        Start-Sleep -Seconds 3
        continue
    }

    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $stdoutLog = Join-Path $logsPath "server-$stamp.stdout.log"
    $stderrLog = Join-Path $logsPath "server-$stamp.stderr.log"
    try {
        Start-Process -FilePath $serverPath -WorkingDirectory $repoRoot `
            -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog `
            -WindowStyle Hidden | Out-Null
    } catch {
        Add-Content -LiteralPath (Join-Path $logsPath 'startup.log') -Value "$(Get-Date -Format o) Server launch failed: $($_.Exception.Message)"
    }
    Start-Sleep -Seconds 4
}

$trayRunning = $false
try {
    $trayRunning = [bool](Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($trayScript) })
} catch { }
if (-not $trayRunning -and (Test-Path -LiteralPath $trayScript)) {
    Start-Process -FilePath 'powershell.exe' -WindowStyle Hidden `
        -ArgumentList @('-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', $trayScript) | Out-Null
}
