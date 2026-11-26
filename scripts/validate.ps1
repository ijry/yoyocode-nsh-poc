param(
    [Parameter(Mandatory = $true)][string]$SherpaLibDir,
    [string]$NshPath = (Join-Path $env:LOCALAPPDATA 'nsh\bin\nsh.exe'),
    [string]$RustupBin = (Join-Path $env:USERPROFILE '.cargo\bin'),
    [string]$Toolchain = '1.97',
    [string]$Python = 'python'
)
$ErrorActionPreference = 'Stop'
$projectDir = Split-Path -Parent $PSScriptRoot
$runDir = Join-Path $projectDir ('.validation\' + [guid]::NewGuid().ToString('N'))
$variables = @('PATH', 'RUSTUP_TOOLCHAIN', 'SHERPA_ONNX_LIB_DIR', 'CODEG_DATA_DIR', 'DOCS_RS', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'CODEG_NSH_POC_WRITES', 'CODEG_NSH_POC_WEB')
$saved = @{}
foreach ($name in $variables) { $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
if (!(Test-Path -LiteralPath $NshPath -PathType Leaf)) { throw "NSH not found: $NshPath" }
if (!(Test-Path -LiteralPath (Join-Path $RustupBin 'rustc.exe') -PathType Leaf)) { throw "rustup shim not found: $RustupBin" }
if (!(Test-Path -LiteralPath (Join-Path $SherpaLibDir 'sherpa-onnx-c-api.lib') -PathType Leaf)) { throw 'Expected the extracted sherpa-onnx 2.0.3 Windows x64 static library directory' }
function Invoke-Nsh([string[]]$CommandArgs) {
    $output = @(& $NshPath @CommandArgs 2>&1)
    $commandExit = $LASTEXITCODE
    $output | ForEach-Object { Write-Host $_ }
    $output | Out-File -LiteralPath (Join-Path $runDir 'validation.log') -Append -Encoding utf8
    if ($commandExit -ne 0) { throw "nsh failed ($commandExit): $CommandArgs" }
    if ($output -match 'panicked at|requires a Tokio context|web probe cleanup failed') {
        throw "NSH emitted a runtime panic despite exit code 0: $CommandArgs"
    }
}
Push-Location $projectDir
try {
    $env:PATH = $RustupBin + ';' + $env:PATH
    $env:RUSTUP_TOOLCHAIN = $Toolchain
    $env:SHERPA_ONNX_LIB_DIR = (Resolve-Path -LiteralPath $SherpaLibDir).Path
    $env:CODEG_NSH_POC_WEB = $null
    $env:CODEG_NSH_POC_WRITES = $null
    $env:DOCS_RS = $null
    $env:RUSTC_WRAPPER = $null
    $env:RUSTC_WORKSPACE_WRAPPER = $null
    $env:CODEG_DATA_DIR = Join-Path $runDir 'empty'
    New-Item -ItemType Directory -Path $runDir -Force | Out-Null
    & rustc --version
    if ($LASTEXITCODE -ne 0) { throw 'Rust toolchain unavailable' }
    Invoke-Nsh -CommandArgs @('--version')
    & $Python -m unittest discover -s tests -p test_fixture.py
    if ($LASTEXITCODE -ne 0) { throw 'Fixture guard regression tests failed' }
    $rustOutput = @(cargo test --manifest-path ext/yoyocode-core/Cargo.toml --quiet 2>&1)
    $rustExit = $LASTEXITCODE
    $rustOutput | ForEach-Object { Write-Host $_ }
    $rustOutput | Out-File -LiteralPath (Join-Path $runDir 'rust-tests.log') -Encoding utf8
    if ($rustExit -ne 0 -or $rustOutput -match 'panicked at|requires a Tokio context|web probe cleanup failed') { throw 'Rust regression tests failed' }
    & node --test tests/conversation-loader.test.mjs tests/acp-reducer.test.mjs
    if ($LASTEXITCODE -ne 0) { throw 'Node regression tests failed' }
    Invoke-Nsh -CommandArgs @('check')
    Invoke-Nsh -CommandArgs @('test', 'tests/Empty.test.tsx', '--junit', (Join-Path $runDir 'empty.xml'))
    Invoke-Nsh -CommandArgs @('test', 'tests/Acp.test.tsx', '--junit', (Join-Path $runDir 'acp.xml'))
    $env:CODEG_DATA_DIR = Join-Path $runDir 'fixture'
    Invoke-Nsh -CommandArgs @('test', 'tests/Bootstrap.test.tsx', '--junit', (Join-Path $runDir 'bootstrap.xml'))
    $database = Join-Path $env:CODEG_DATA_DIR 'codeg.db'
    & $Python (Join-Path $PSScriptRoot 'fixture.py') $database
    if ($LASTEXITCODE -ne 0) { throw 'Fixture seeding failed' }
    Invoke-Nsh -CommandArgs @('test', 'App.test.tsx', '--junit', (Join-Path $runDir 'app.xml'))
    & $Python (Join-Path $PSScriptRoot 'fixture.py') $database --verify
    if ($LASTEXITCODE -ne 0) { throw 'Fixture verification failed' }
    Invoke-Nsh -CommandArgs @('test', 'tests/Events.test.tsx', '--filter', 'read-only gate', '--junit', (Join-Path $runDir 'events-readonly.xml'))
    & $Python (Join-Path $PSScriptRoot 'fixture.py') $database --verify
    if ($LASTEXITCODE -ne 0) { throw 'Read-only event fixture verification failed' }
    $env:CODEG_NSH_POC_WRITES = '1'
    Invoke-Nsh -CommandArgs @('test', 'tests/Events.test.tsx', '--filter', 'rename persists', '--junit', (Join-Path $runDir 'events-write.xml'))
    & $Python (Join-Path $PSScriptRoot 'fixture.py') $database --verify --expect-renamed
    if ($LASTEXITCODE -ne 0) { throw 'Write/event fixture verification failed' }
    Invoke-Nsh -CommandArgs @('test', 'tests/Web.test.tsx', '--filter', 'disabled probe', '--junit', (Join-Path $runDir 'web-disabled.xml'))
    $env:CODEG_NSH_POC_WEB = '1'
    Invoke-Nsh -CommandArgs @('test', 'tests/Web.test.tsx', '--filter', 'real HTTP', '--junit', (Join-Path $runDir 'web.xml'))
    & $Python (Join-Path $PSScriptRoot 'fixture.py') $database --verify --expect-renamed
    if ($LASTEXITCODE -ne 0) { throw 'Web fixture verification failed' }
    Write-Output "Validation passed. Isolated databases and JUnit reports: $runDir"
} finally {
    Pop-Location
    foreach ($name in $variables) { [Environment]::SetEnvironmentVariable($name, $saved[$name], 'Process') }
}




