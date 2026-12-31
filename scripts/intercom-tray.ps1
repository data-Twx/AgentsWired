#Requires -Version 5.1

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$script:RepoRoot = Join-Path $HOME 'mammouthCode\serveur_api_agentCOM_andDB'
$script:TargetRoot = Join-Path $script:RepoRoot 'target'
$script:LogRoot = Join-Path $script:RepoRoot 'logs'
$script:HealthUri = 'http://127.0.0.1:10240/health'

if (-not (Test-Path -LiteralPath $script:RepoRoot)) {
    [System.Windows.Forms.MessageBox]::Show("Dossier du projet introuvable : $script:RepoRoot", 'Intercom') | Out-Null
    exit 1
}

$envPath = Join-Path $script:RepoRoot '.env'
if (Test-Path -LiteralPath $envPath) {
    $listenLine = Get-Content -LiteralPath $envPath | Where-Object { $_ -match '^LISTEN_ADDR=' } | Select-Object -First 1
    if ($listenLine) {
        $listenAddress = $listenLine.Substring('LISTEN_ADDR='.Length).Trim().Trim('"', "'")
        if ($listenAddress -match '^\[(.+)\]:(\d+)$') {
            $healthHost = $Matches[1]
            $healthPort = $Matches[2]
        } elseif ($listenAddress -match '^([^:]+):(\d+)$') {
            $healthHost = $Matches[1]
            $healthPort = $Matches[2]
        }
        if ($healthHost -and $healthPort) {
            if ($healthHost -in @('0.0.0.0', '::')) { $healthHost = '127.0.0.1' }
            $script:HealthUri = "http://${healthHost}:${healthPort}/health"
        }
    }
}

function Get-ServerProcess {
    $expectedPaths = @(
        (Join-Path $script:TargetRoot 'release\agent_comms_api.exe'),
        (Join-Path $script:TargetRoot 'debug\agent_comms_api.exe')
    ) | ForEach-Object { [System.IO.Path]::GetFullPath($_) }

    try {
        foreach ($candidate in Get-CimInstance -ClassName Win32_Process -Filter "Name='agent_comms_api.exe'") {
            if ($candidate.ExecutablePath -and $expectedPaths -contains [System.IO.Path]::GetFullPath($candidate.ExecutablePath)) {
                return Get-Process -Id $candidate.ProcessId -ErrorAction SilentlyContinue
            }
        }
    } catch { }
    return $null
}

function Test-ServerHealth {
    $request = $null
    $response = $null
    try {
        $request = [System.Net.WebRequest]::Create($script:HealthUri)
        $request.Method = 'GET'
        $request.Timeout = 900
        $response = $request.GetResponse()
        return ([int]$response.StatusCode -eq 200)
    } catch {
        return $false
    } finally {
        if ($response) { $response.Close() }
    }
}

function Set-MenuStatus {
    $serverProcess = Get-ServerProcess
    $healthy = Test-ServerHealth
    if ($healthy) {
        if ($serverProcess) {
            $script:StatusItem.Text = "Serveur : actif (PID $($serverProcess.Id))"
            $script:NotifyIcon.Text = 'Intercom : serveur actif'
        } else {
            $script:StatusItem.Text = 'Serveur : actif (lancé ailleurs)'
            $script:NotifyIcon.Text = 'Intercom : serveur actif'
        }
    } elseif ($serverProcess) {
        $script:StatusItem.Text = "Serveur : démarrage (PID $($serverProcess.Id))"
        $script:NotifyIcon.Text = 'Intercom : démarrage du serveur'
    } else {
        $script:StatusItem.Text = 'Serveur : arrêté'
        $script:NotifyIcon.Text = 'Intercom : serveur arrêté'
    }
    $script:StopItem.Enabled = [bool]$serverProcess
    $script:RestartItem.Enabled = [bool]$serverProcess
}

function Start-Server {
    if (Get-ServerProcess) {
        Set-MenuStatus
        return
    }
    if (Test-ServerHealth) {
        [System.Windows.Forms.MessageBox]::Show('Le serveur répond déjà sur son adresse configurée.', 'Intercom') | Out-Null
        Set-MenuStatus
        return
    }

    $binaryPath = Join-Path $script:TargetRoot 'release\agent_comms_api.exe'
    if (-not (Test-Path -LiteralPath $binaryPath)) {
        $binaryPath = Join-Path $script:TargetRoot 'debug\agent_comms_api.exe'
    }
    if (-not (Test-Path -LiteralPath $binaryPath)) {
        [System.Windows.Forms.MessageBox]::Show("Binaire Rust absent. Compile-le d'abord avec :`n`ncargo build --release", 'Intercom') | Out-Null
        return
    }

    New-Item -ItemType Directory -Path $script:LogRoot -Force | Out-Null
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $stdoutLog = Join-Path $script:LogRoot "server-$stamp.stdout.log"
    $stderrLog = Join-Path $script:LogRoot "server-$stamp.stderr.log"
    try {
        Start-Process -FilePath $binaryPath -WorkingDirectory $script:RepoRoot `
            -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog `
            -WindowStyle Hidden | Out-Null
        Set-MenuStatus
    } catch {
        [System.Windows.Forms.MessageBox]::Show("Impossible de démarrer le serveur : $($_.Exception.Message)", 'Intercom') | Out-Null
    }
}

function Stop-Server {
    $serverProcess = Get-ServerProcess
    if (-not $serverProcess) {
        [System.Windows.Forms.MessageBox]::Show("Aucun processus Intercom du dépôt n’est à arrêter.", 'Intercom') | Out-Null
        Set-MenuStatus
        return
    }
    try {
        $serverProcess.Kill()
        $serverProcess.WaitForExit(5000)
    } catch {
        [System.Windows.Forms.MessageBox]::Show("Impossible d’arrêter le serveur : $($_.Exception.Message)", 'Intercom') | Out-Null
    }
    Set-MenuStatus
}

function Restart-Server {
    if (-not (Get-ServerProcess)) {
        [System.Windows.Forms.MessageBox]::Show("Le serveur n’a pas été lancé depuis ce binaire du dépôt; le menu ne peut pas le redémarrer.", 'Intercom') | Out-Null
        Set-MenuStatus
        return
    }
    Stop-Server
    Start-Sleep -Milliseconds 400
    Start-Server
}

function Open-ServerLogs {
    $latestStdout = Get-ChildItem -LiteralPath $script:LogRoot -Filter 'server-*.stdout.log' -File -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
    $logs = @()
    if ($latestStdout) {
        $sessionPrefix = $latestStdout.Name -replace '\.stdout\.log$', ''
        $logs = @($latestStdout)
        $stderrLog = Get-Item -LiteralPath (Join-Path $script:LogRoot "$sessionPrefix.stderr.log") -ErrorAction SilentlyContinue
        if ($stderrLog) { $logs += $stderrLog }
    }
    if ($logs.Count -eq 0) {
        [System.Windows.Forms.MessageBox]::Show('Aucun journal trouvé. Démarre le serveur depuis ce menu pour créer les journaux.', 'Intercom') | Out-Null
        return
    }
    foreach ($log in $logs) {
        Start-Process -FilePath 'notepad.exe' -ArgumentList ('"' + $log.FullName + '"') | Out-Null
    }
}

$script:Menu = New-Object System.Windows.Forms.ContextMenuStrip
$script:StatusItem = New-Object -TypeName System.Windows.Forms.ToolStripMenuItem -ArgumentList 'Serveur : vérification…'
$script:StatusItem.Enabled = $false
$script:StartItem = New-Object -TypeName System.Windows.Forms.ToolStripMenuItem -ArgumentList 'Démarrer le serveur'
$script:StopItem = New-Object -TypeName System.Windows.Forms.ToolStripMenuItem -ArgumentList 'Arrêter le serveur'
$script:RestartItem = New-Object -TypeName System.Windows.Forms.ToolStripMenuItem -ArgumentList 'Redémarrer le serveur'
$logsItem = New-Object -TypeName System.Windows.Forms.ToolStripMenuItem -ArgumentList 'Ouvrir les logs dans Notepad'
$exitItem = New-Object -TypeName System.Windows.Forms.ToolStripMenuItem -ArgumentList 'Fermer le menu'

$script:StartItem.add_Click({ Start-Server })
$script:StopItem.add_Click({ Stop-Server })
$script:RestartItem.add_Click({ Restart-Server })
$logsItem.add_Click({ Open-ServerLogs })
$exitItem.add_Click({ $script:NotifyIcon.Visible = $false; [System.Windows.Forms.Application]::Exit() })
$script:Menu.Items.AddRange(@($script:StatusItem, (New-Object System.Windows.Forms.ToolStripSeparator), $script:StartItem, $script:StopItem, $script:RestartItem, (New-Object System.Windows.Forms.ToolStripSeparator), $logsItem, (New-Object System.Windows.Forms.ToolStripSeparator), $exitItem))

$script:NotifyIcon = New-Object System.Windows.Forms.NotifyIcon
$iconPath = Join-Path (Split-Path -Parent $PSScriptRoot) 'assets\intercom-tray.ico'
if (Test-Path -LiteralPath $iconPath) {
    $script:TrayIcon = New-Object -TypeName System.Drawing.Icon -ArgumentList $iconPath
    $script:NotifyIcon.Icon = $script:TrayIcon
} else {
    $script:TrayIcon = [System.Drawing.SystemIcons]::Application
    $script:NotifyIcon.Icon = $script:TrayIcon
}
$script:NotifyIcon.Text = 'Intercom : démarrage'
$script:NotifyIcon.ContextMenuStrip = $script:Menu
$script:NotifyIcon.Visible = $true
$script:NotifyIcon.add_DoubleClick({ Set-MenuStatus; $script:Menu.Show([System.Windows.Forms.Cursor]::Position) })

$script:Timer = New-Object System.Windows.Forms.Timer
$script:Timer.Interval = 5000
$script:Timer.add_Tick({ Set-MenuStatus })
$script:Timer.Start()
Set-MenuStatus
[System.Windows.Forms.Application]::Run()

$script:Timer.Stop()
$script:NotifyIcon.Visible = $false
$script:NotifyIcon.Dispose()
$script:Menu.Dispose()
$script:TrayIcon.Dispose()
