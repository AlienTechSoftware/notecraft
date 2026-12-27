# wasm.ps1 - build the browser (WASM) version of NoteCraft and serve it on this computer.
#
# Called by run.cmd:  run.cmd --wasm build | start | stop
#
#   build  Clones the current commit to local\wasm\src (the working tree is never changed), then runs the
#          website pipeline's steps there: the web patches, trunk, wasm-opt, the integrity rehash, the demo
#          bundle and the OCR models. The result is local\wasm\dist. A failing step stops the build before
#          the previous dist is replaced.
#   start  Serves local\wasm\dist on http://127.0.0.1:8080/ in the background, and checks that it runs.
#   stop   Stops that server, but only the process this script started (its PID and start time are kept).
#
# Needs: trunk, Python 3 with pyyaml, and network access the first time, for the shared assets.
# wasm-opt is found on PATH, or downloaded once into local\wasm\tools (binaryen version_133, as the
# pipeline pins it).

param(
    [Parameter(Mandatory = $true)][ValidateSet('build', 'start', 'stop')][string]$Action,
    [int]$Port = 8080
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$wasm = Join-Path $repo 'local\wasm'
$src = Join-Path $wasm 'src'
$dist = Join-Path $wasm 'dist'
$serverState = Join-Path $wasm 'server.json'
$serverLog = Join-Path $wasm 'server.log'
New-Item -ItemType Directory -Force -Path $wasm | Out-Null

# Runs a native command and stops the build when it fails, so a broken step never ships.
function Invoke-Checked {
    param([string]$What, [scriptblock]$Command)
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)." }
}

function Get-WasmOpt {
    $found = Get-Command wasm-opt -ErrorAction SilentlyContinue
    if ($found) { return $found.Source }
    $tools = Join-Path $wasm 'tools'
    $exe = Join-Path $tools 'binaryen-version_133\bin\wasm-opt.exe'
    if (-not (Test-Path $exe)) {
        New-Item -ItemType Directory -Force -Path $tools | Out-Null
        $archive = Join-Path $tools 'binaryen.tar.gz'
        Invoke-WebRequest -Uri 'https://github.com/WebAssembly/binaryen/releases/download/version_133/binaryen-version_133-x86_64-windows.tar.gz' -OutFile $archive -UseBasicParsing
        tar -xzf $archive -C $tools
    }
    return $exe
}

function Invoke-Build {
    if (-not (Test-Path (Join-Path $src '.git'))) {
        Invoke-Checked 'git clone' { git clone --quiet --local $repo $src }
    }
    # The clone follows the current commit of this checkout.
    $head = git -C $repo rev-parse HEAD
    Invoke-Checked 'git fetch' { git -C $src fetch --quiet $repo HEAD }
    Invoke-Checked 'git checkout' { git -C $src checkout --quiet --force $head }
    Invoke-Checked 'git clean' { git -C $src clean -fdq }

    Push-Location $src
    try {
        # The shared assets at this commit's pin (assets.lock), inside the clone: the code and the page template
        # read them from .notecraft-assets there. git clean leaves the folder alone, as git ignores it.
        $env:NOTECRAFT_ASSETS = Join-Path $src '.notecraft-assets'
        Invoke-Checked 'the shared assets' { cargo xtask assets-fetch }

        Invoke-Checked 'apply-web-diff' { python .github/web-build/apply-web-diff.py . .github/web-build/web.diff }
        Invoke-Checked 'apply-web-patches' { python .github/web-build/apply-web-patches.py . .github/web-build/patches.yaml }

        # Wasm SIMD, as the pipeline sets it.
        New-Item -ItemType Directory -Force -Path '.cargo' | Out-Null
        Add-Content -Path '.cargo\config.toml' -Value "[target.wasm32-unknown-unknown]`nrustflags = [`"-Ctarget-feature=+simd128`"]"

        $demo = Join-Path $src 'website\demo'
        if (Test-Path $demo) { Remove-Item -Recurse -Force $demo }
        Push-Location 'apps\notecraft-web'
        try { Invoke-Checked 'trunk build' { trunk build --release --dist $demo --public-url ./ } } finally { Pop-Location }

        $wasmOpt = Get-WasmOpt
        foreach ($file in Get-ChildItem (Join-Path $demo '*.wasm')) {
            # -O1, not -O3: -O3 ran for over 20 minutes on this build (2026-11-28).
            Invoke-Checked 'wasm-opt' {
                & $wasmOpt -O1 --strip-debug --enable-bulk-memory --enable-bulk-memory-opt --enable-call-indirect-overlong `
                    --enable-multivalue --enable-mutable-globals --enable-nontrapping-float-to-int --enable-reference-types `
                    --enable-sign-ext --enable-simd --enable-tail-call $file.FullName -o $file.FullName
            }
        }
        Invoke-Checked 'the integrity rehash' { python .github/web-build/rehash_wasm_integrity.py website/demo/index.html website/demo }

        $version = (python -c "import tomllib; print(tomllib.load(open('Cargo.toml','rb'))['workspace']['package']['version'])").Trim()
        Invoke-Checked 'the demo bundle' { python .github/web-build/bundle_demo.py docs/demo/DemoNotebook website/demo/welcome-notebook.zip --version $version }

        # The OCR models, which the browser reads from models/ocr beside the app, and their credit.
        $models = Join-Path $demo 'models\ocr'
        New-Item -ItemType Directory -Force -Path $models | Out-Null
        Copy-Item (Join-Path $env:NOTECRAFT_ASSETS 'shared\models\ocr\*') $models
        Copy-Item (Join-Path $src 'ATTRIBUTION.md') $models
    } finally {
        Pop-Location
    }

    # The server holds the old folder open, so it stops before the folder is replaced.
    Stop-WasmServer
    if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
    Copy-Item -Recurse (Join-Path $src 'website\demo') $dist
    Write-Host "Built the web version into $dist"
}

# The server's record: its process id and start time together, so a reused id is never taken for it.
function Get-ServerProcess {
    if (-not (Test-Path $serverState)) { return $null }
    $state = Get-Content $serverState -Raw | ConvertFrom-Json
    $process = Get-Process -Id $state.pid -ErrorAction SilentlyContinue
    if ($process -and $process.StartTime.ToString('o') -eq $state.started) { return $process }
    Remove-Item $serverState -ErrorAction SilentlyContinue
    return $null
}

function Start-WasmServer {
    if (-not (Test-Path $dist)) { throw "Nothing built yet: run.cmd --wasm build first." }
    if (Get-ServerProcess) { Write-Host "Already running: http://127.0.0.1:$Port/"; return }
    $server = Start-Process -FilePath 'python' -ArgumentList '-m', 'http.server', "$Port", '--bind', '127.0.0.1' `
        -WorkingDirectory $dist -PassThru -WindowStyle Hidden -RedirectStandardError $serverLog
    Start-Sleep -Seconds 2
    if ($server.HasExited) {
        $reason = if (Test-Path $serverLog) { Get-Content $serverLog -Raw } else { '' }
        throw "The web server did not start (port $Port in use?). $reason"
    }
    $record = @{ pid = $server.Id; started = $server.StartTime.ToString('o') } | ConvertTo-Json
    Set-Content -Path $serverState -Value $record
    Write-Host "Serving the web version at http://127.0.0.1:$Port/ (stop with run.cmd --wasm stop)"
}

function Stop-WasmServer {
    $process = Get-ServerProcess
    if ($process) {
        Stop-Process -Id $process.Id -Force
        Write-Host "Stopped the web server."
    } else {
        Write-Host "The web server is not running."
    }
    if (Test-Path $serverState) { Remove-Item $serverState }
}

switch ($Action) {
    'build' { Invoke-Build }
    'start' { Start-WasmServer }
    'stop'  { Stop-WasmServer }
}
