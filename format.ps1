$env:Path="$HOME\.rustup\toolchains\stable-x86_64-pc-windows-gnu\bin;$env:Path"
$tool="out/rustfmt-1.100.0-x86_64-pc-windows-gnu/rustfmt-preview/bin/rustfmt.exe"
if (!(Test-Path $tool)) {
 curl.exe -fsSL https://static.rust-lang.org/dist/2026-11-12/rustfmt-1.100.0-x86_64-pc-windows-gnu.tar.xz -o out/fmt.xz
 if ((Get-FileHash out/fmt.xz).Hash -ne 'f8727e91a31321bf98d59522e027e8375c127f4a12bd5fb75b3f8216427b38bd'){throw 'checksum'}
 tar -xf out/fmt.xz -C out
}
& $tool --edition 2021 src/main.rs
