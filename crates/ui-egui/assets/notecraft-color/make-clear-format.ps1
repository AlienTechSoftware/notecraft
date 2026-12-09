# One-time generator for clear_format.svg (the A with an eraser, Clear formatting).
# Run once from the repository root:
#   powershell -ExecutionPolicy Bypass -File crates\ui-egui\assets\notecraft-color\make-clear-format.ps1
# The SVG is committed; the app loads the SVG, not this script.
$out = Join-Path $PSScriptRoot 'clear_format.svg'
$svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="M3.5 18.5 9 5.5l5.5 13" fill="none" stroke="#767676" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><path d="M5.8 13.6h6.4" fill="none" stroke="#767676" stroke-width="2" stroke-linecap="round"/><path d="M14.6 17.2l4.1-8.6a1.2 1.2 0 0 1 1.6-.5l2.2 1a1.2 1.2 0 0 1 .5 1.6L18.9 19.3H16a1.4 1.4 0 0 1-1.4-2.1z" fill="#F4A6B5" stroke="#C4314B" stroke-width="1.2" stroke-linejoin="round"/><path d="M16.2 13.1l3.6 1.7" fill="none" stroke="#C4314B" stroke-width="1.2" stroke-linecap="round"/><path d="M13.5 20.8h8" fill="none" stroke="#8A8886" stroke-width="1.2" stroke-linecap="round"/></svg>'
[IO.File]::WriteAllText($out, $svg + "`n", (New-Object Text.UTF8Encoding($false)))
Write-Output "wrote $out"
