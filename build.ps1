# Tests and builds the program. The finished file: target\release\AsciiEye.exe
# You need Rust: https://rustup.rs
Push-Location $PSScriptRoot
try {
    cargo test --release --locked --workspace
    if ($LASTEXITCODE -ne 0) { throw 'The tests failed' }
    cargo build --release --locked --workspace
    if ($LASTEXITCODE -ne 0) { throw 'The build failed' }
}
finally { Pop-Location }
