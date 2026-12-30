$ErrorActionPreference = 'Stop'
$version = (Get-Content tauri.conf.json -Raw | ConvertFrom-Json).version
$zip = "AutoFlow-v$version-windows-x64-portable.zip"
$source = 'https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/bedba21e-005c-4139-81c2-3d01146d4940/Microsoft.WebView2.FixedVersionRuntime.159.0.4402.78.x64.cab'
$expected = 'd54077f554cd2c9091184320396a4264dc21507c21c5985b487287ab9840682a'
$stage = Join-Path $env:RUNNER_TEMP 'AutoFlow portable'
New-Item -Type Directory $stage | Out-Null
$cab = Join-Path $env:RUNNER_TEMP 'webview.cab'
curl.exe --fail --location --retry 3 --output $cab $source
if ($LASTEXITCODE -ne 0 -or (Get-FileHash $cab).Hash -ne $expected) { throw 'Fixed runtime checksum mismatch' }
expand.exe $cab '-F:*' $stage | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Runtime expansion failed' }
Rename-Item (Join-Path $stage 'Microsoft.WebView2.FixedVersionRuntime.159.0.4402.78.x64') runtime
Copy-Item target/release/autoflow.exe (Join-Path $stage 'AutoFlow.exe')
Copy-Item LICENSE,README.md $stage
$worker = Join-Path $stage 'browser'
New-Item -Type Directory (Join-Path $worker 'node_modules') -Force | Out-Null
Copy-Item browser/worker.cjs $worker
$node = (Get-Command node.exe).Source
Copy-Item $node $worker
$license = Join-Path (Split-Path $node) 'LICENSE'
if (Test-Path $license) {
    Copy-Item $license (Join-Path $worker 'LICENSE-node.txt')
} else {
    $nodeVersion = node -p process.version
    curl.exe --fail --location --retry 3 "https://raw.githubusercontent.com/nodejs/node/$nodeVersion/LICENSE" -o (Join-Path $worker 'LICENSE-node.txt')
    if ($LASTEXITCODE -ne 0) { throw 'Missing Node license' }
}
Copy-Item node_modules/playwright-core (Join-Path $worker 'node_modules') -Recurse

Set-Content (Join-Path $stage 'portable.txt') 'AutoFlow for Windows x64. Extract together with runtime/. Keep data/ private.'
# Create the archive before the first launch so it cannot include a profile or database.
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::CreateFromDirectory($stage,(Join-Path $pwd $zip),[IO.Compression.CompressionLevel]::Fastest,$false)
Set-Content "$zip.sha256" "$((Get-FileHash $zip).Hash.ToLower())  $zip" -Encoding ascii
$check = Join-Path $env:RUNNER_TEMP 'Extracted AutoFlow'
[IO.Compression.ZipFile]::ExtractToDirectory((Join-Path $pwd $zip),$check)
$env:PORTABLE_WORKER = Join-Path $check 'browser/worker.cjs'
& (Join-Path $check 'browser/node.exe') tests/browser.cjs
if ($LASTEXITCODE -ne 0) { throw 'Packaged Edge test failed' }
foreach ($i in 1,2) {
    $p = Start-Process (Join-Path $check 'AutoFlow.exe') -PassThru
    try {
        for ($n=0; $n -lt 60; $n++) {
            Start-Sleep -Milliseconds 500
            $p.Refresh()
            if ($p.HasExited) { throw "Unexpected exit $($p.ExitCode)" }
            $runtime = Get-Process msedgewebview2 -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $check 'runtime\msedgewebview2.exe') }
            if ($runtime -and (Test-Path "$check/data/workflows.sqlite") -and $p.MainWindowTitle -eq 'AutoFlow - Local workspace') { break }
        }
        if ($n -eq 60) { throw 'Application did not start with its bundled WebView2 runtime' }
        Write-Host "Launch $i passed after $($n+1) half-second polls"
    } finally {
        if (!$p.HasExited) { $null = $p.CloseMainWindow(); if (!$p.WaitForExit(4000)) { $p.Kill() } }
    }
    if ($i -eq 1) {
        Start-Sleep -Seconds 2
        $next = Join-Path $env:RUNNER_TEMP 'Relocated AutoFlow'
        Move-Item $check $next
        $check = $next
    }
}
