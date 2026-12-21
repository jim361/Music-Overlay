# Dot-source before invoking cargo when Rust is installed in the project.
$localTools = Join-Path $PSScriptRoot '..\.tools'
if (Test-Path -LiteralPath "$localTools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = (Resolve-Path "$localTools\cargo").Path
    $env:RUSTUP_HOME = (Resolve-Path "$localTools\rustup").Path
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
}
