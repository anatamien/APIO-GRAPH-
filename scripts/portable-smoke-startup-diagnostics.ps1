param([Parameter(Mandatory)][int]$AppProcess,[Parameter(Mandatory)][int]$DebugPort)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows') { throw 'Runner only' }
$info = [ordered]@{ interactive=[Environment]::UserInteractive; desktopSession=([Diagnostics.Process]::GetCurrentProcess().SessionId -gt 0); appAlive=$false; appSameSession=$false; appWindow=$false; webViewDescendants=0; debugArgSeen=$false; loopbackListener=$false; loopbackOwnedByWebView=$false; evergreenRegistered=$false }
$app = Get-Process -Id $AppProcess -ErrorAction SilentlyContinue
if ($app) {
  $info.appAlive = $true
  $info.appSameSession = $app.SessionId -eq [Diagnostics.Process]::GetCurrentProcess().SessionId
  $info.appWindow = $app.MainWindowHandle -ne [IntPtr]::Zero
}
$all = @(Get-CimInstance Win32_Process)
$owned = @($AppProcess)
do {
  $before = $owned.Count
  $owned += @($all | Where-Object { $_.ParentProcessId -in $owned -and $_.ProcessId -notin $owned } | ForEach-Object ProcessId)
} while ($owned.Count -gt $before)
$webViews = @($all | Where-Object { $_.ProcessId -in $owned -and $_.Name -eq 'msedgewebview2.exe' })
$info.webViewDescendants = $webViews.Count
$info.debugArgSeen = @($webViews | Where-Object { $_.CommandLine -match ('--remote-debugging-port=' + $DebugPort + '(?:\s|$|")') }).Count -gt 0
$listener = @(Get-NetTCPConnection -LocalAddress 127.0.0.1 -LocalPort $DebugPort -State Listen -ErrorAction SilentlyContinue)
$info.loopbackListener = $listener.Count -gt 0
$info.loopbackOwnedByWebView = @($listener | Where-Object { $_.OwningProcess -in @($webViews.ProcessId) }).Count -gt 0
foreach ($base in 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients','HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients','HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients') {
  foreach ($key in (Get-ChildItem -LiteralPath $base -ErrorAction SilentlyContinue)) {
    $record = Get-ItemProperty -LiteralPath $key.PSPath
    if ($record.name -like '*WebView2 Runtime*' -and $record.pv -match '^\d+\.\d+\.\d+\.\d+$' -and $record.pv -ne '0.0.0.0') { $info.evergreenRegistered = $true }
  }
}
$info | ConvertTo-Json -Compress
