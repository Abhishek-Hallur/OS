"""Local-only cross build. No rustup mutation, host linker or disk utility."""
from pathlib import Path
import sys, os, subprocess as sp, hashlib, tarfile, tomllib, shutil
from struct import pack, pack_into, unpack

root = Path(__file__).resolve().parent
os.chdir(root)
out = root / 'out'
out.mkdir(exist_ok=True)
os.environ.update(TEMP=str(out), TMP=str(out), TMPDIR=str(out))
host = 'x86_64-pc-windows-gnu'
rust = Path(os.environ.get('LUMA_RUST', Path.home() / '.rustup/toolchains' / ('stable-' + host)))
rust = rust.resolve()
cargo = rust / 'bin/cargo.exe'
os.environ['RUSTC'] = str(rust / 'bin/rustc.exe')
os.environ['CARGO_BUILD_JOBS'] = '1'
os.environ['CARGO_HOME'] = str(out / 'cargo-home')
target = 'x86_64-unknown-uefi'
sysroot = out / 'sys'
if not (sysroot / 'lib/rustlib' / target / 'lib').exists():
    pkg = tomllib.loads((rust / 'lib/rustlib/multirust-channel-manifest.toml').read_text())['pkg']['rust-std']['target'][target]
    archive = out / 'std.xz'
    if not archive.exists() or hashlib.sha256(archive.read_bytes()).hexdigest() != pkg['xz_hash']:
        sp.run(['curl.exe', '-fsSL', pkg['xz_url'], '-o', archive], check=True)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != pkg['xz_hash']:
        raise ValueError('target checksum')
    with tarfile.open(archive) as t:
        t.extractall(out, filter='data')
    src = out / pkg['xz_url'].split('/')[-1][:-7] / ('rust-std-' + target) / 'lib'
    shutil.copytree(src, sysroot / 'lib', dirs_exist_ok=True)

import art, seed
seed.generate()

from PIL import Image, ImageFont, ImageDraw
for suffix, cw, ch, sizes in [
    ('', 32, 36, [(14, 400), (17, 400), (23, 400)]),
    ('-125', 32, 38, [(18, 400), (21, 400), (29, 400)]),
    ('-150', 36, 44, [(21, 400), (26, 400), (35, 400)]),
    ('-200', 48, 56, [(28, 400), (34, 400), (46, 400)]),
]:
    with (out / ('font' + suffix)).open('wb') as f:
        for size, weight in sizes:
            font = ImageFont.truetype('assets/Manrope.ttf', size)
            font.set_variation_by_axes([weight])
            for c in map(chr, range(32, 127)):
                im = Image.new('L', (cw, ch))
                ImageDraw.Draw(im).text((1, size + 1), c, font=font, anchor='ls', fill=255)
                f.write(bytes([round(font.getlength(c))]) + im.tobytes())

lld_path = str(rust / 'lib/rustlib' / host / 'bin/rust-lld.exe')
sysroot_abs = str(sysroot.resolve())

# Compile standalone PE32+ processes via separate apps/Cargo.toml manifest.
apps_env = os.environ.copy()
apps_env['CARGO_TARGET_X86_64_UNKNOWN_UEFI_RUSTFLAGS'] = f'--sysroot {sysroot_abs}'
apps_env['CARGO_TARGET_X86_64_UNKNOWN_UEFI_LINKER'] = lld_path
for name in ['calc', 'words', 'writer', 'gui_apps'] + (['probe'] if 'isolation' in sys.argv else []):
    sp.run([
        cargo, 'rustc', '--locked',
        '--manifest-path', 'apps/Cargo.toml',
        '--target', target,
        '--bin', name,
        '--release',
        '--',
        '-C', 'link-arg=/timestamp:0',
        '-C', 'link-arg=/entry:app_entry',
        '-C', 'link-arg=/subsystem:native',
        '-C', 'link-arg=/base:0x100000000',
        '-C', 'link-arg=/fixed',
        '-C', 'link-arg=/debug:none',
    ], env=apps_env, check=True)
    shutil.copy2(root / 'apps/target' / target / 'release' / f'{name}.efi', out / f'{name}.exe')

assert (out / 'calc.exe').stat().st_size <= 3072, 'calc.exe exceeds 3072 bytes'
assert (out / 'words.exe').stat().st_size <= 3072, 'words.exe exceeds 3072 bytes'

# Verify gui_apps.exe has zero writable sections and <= 93 section pages (ARENA[3] = 144 pages).
gui_bin = (out / 'gui_apps.exe').read_bytes()
pe_off = unpack('<I', gui_bin[60:64])[0]
n_sec = unpack('<H', gui_bin[pe_off + 6:pe_off + 8])[0]
opt_sz = unpack('<H', gui_bin[pe_off + 20:pe_off + 22])[0]
sec_off = pe_off + 24 + opt_sz
sec_pages = 0
for si in range(n_sec):
    sh = gui_bin[sec_off + si * 40:sec_off + (si + 1) * 40]
    vsz, vaddr, rsz, rptr, flags = unpack('<IIIII', sh[8:20] + sh[20:24] + sh[36:40])
    assert (flags & 0x80000000) == 0, f'gui_apps.exe has writable section flags={flags:#x}'
    sec_pages += (vsz + 4095) // 4096
assert sec_pages <= 93, f'gui_apps.exe too large: {sec_pages} pages'

if 'isolation' in sys.argv:
    elf_env = os.environ.copy()
    elf_env['RUSTC_BOOTSTRAP'] = '1'
    elf_obj = out / 'elf_probe.o'
    sp.run([
        str(rust / 'bin/rustc.exe'),
        '--edition', '2021',
        '--target', 'x86_64-unknown-none',
        '--emit=obj',
        '-O',
        '-C', 'panic=abort',
        '-C', 'codegen-units=1',
        '-C', 'relocation-model=static',
        'apps/elf_probe/main.rs',
        '-o', str(elf_obj),
    ], env=elf_env, check=True)
    sp.run([
        lld_path,
        '-flavor', 'gnu',
        '-T', 'apps/elf_probe/linker.ld',
        '-z', 'max-page-size=4096',
        '--no-pie',
        str(elf_obj),
        '-o', str(out / 'elf_probe.elf'),
    ], check=True)

userprobe = 'isolation' in sys.argv
probe = 'fault' in sys.argv
efi = out / ('FAULT.EFI' if probe else 'USERTEST.EFI' if userprobe else 'BOOTX64.EFI')

k_env = os.environ.copy()
k_rustflags = f'--sysroot {sysroot_abs} -C link-arg=/timestamp:0'
if probe:
    k_rustflags += ' --cfg fault_probe'
elif userprobe:
    k_rustflags += ' --cfg user_probe'
k_env['CARGO_TARGET_X86_64_UNKNOWN_UEFI_RUSTFLAGS'] = k_rustflags
k_env['CARGO_TARGET_X86_64_UNKNOWN_UEFI_LINKER'] = lld_path

sp.run([
    cargo, 'build', '--locked',
    '--target', target,
    '--bin', 'luma_kernel',
    '--release',
], env=k_env, check=True)
shutil.copy2(root / 'target' / target / 'release' / 'luma_kernel.efi', efi)

# FAT16, 512 byte clusters, two mirrored allocation tables.
data = bytearray(efi.read_bytes())
# LLD includes a checkout-dependent CodeView GUID even with timestamp zero.
# No symbol database ships with the ISO. Clear only this linker's GUID prefix.
for pdb_name in (b'luma_kernel.pdb\0', efi.stem.encode() + b'.pdb\0'):
    tag = data.find(b'LLD PDB.\x01\0\0\0' + pdb_name)
    if tag >= 12 and data[tag - 12:tag - 8] == b'RSDS':
        data[tag - 8:tag] = bytes(8)
        efi.write_bytes(data)
        break
n = (len(data) + 511) // 512
assert n < 16200, f'EFI image too large: {len(data)} bytes ({n} sectors)'
fat = bytearray(16384 * 512)
pack_into('<3s8sHBHBHHBHHHII3BI11s8s', fat, 0, b'\xeb\x3c\x90', b'LUMA    ', 512, 1, 1, 2, 512, 16384, 248, 64, 32, 64, 0, 0, 128, 0, 41, 2026, b'LUMA       ', b'FAT16   ')
fat[510:512] = b'\x55\xaa'
chain = [65528, 65535, 65535, 65535] + list(range(5, 4 + n)) + [65535]
for sector in (1, 65):
    pack_into('<%dH' % len(chain), fat, sector * 512, *chain)
def entry(s, i, name, cluster, size=0):
    pack_into('<11sB14xHI', fat, s * 512 + i * 32, name.encode().ljust(11), 32 if size else 16, cluster, size)
entry(129, 0, 'EFI', 2)
for s, c, parent in [(161, 2, 0), (162, 3, 2)]:
    entry(s, 0, '.', c)
    entry(s, 1, '..', parent)
entry(161, 2, 'BOOT', 3)
entry(162, 2, 'BOOTX64 EFI', 4, len(data))
fat[163 * 512:163 * 512 + len(data)] = data
# ISO9660 and UEFI El Torito no-emulation boot catalog
iso = bytearray(24 * 2048) + fat
def both(x, t='I'):
    return pack('<' + t, x) + pack('>' + t, x)
def put(s, p, b):
    iso[s * 2048 + p:s * 2048 + p + len(b)] = b
def record(s, size, name, d=0):
    length = (33 + len(name) + 1) & ~1
    return (bytes([length, 0]) + both(s) + both(size) + bytes([126, 1, 1, 0, 0, 0, 0, d, 0, 0]) + both(1, 'H') + bytes([len(name)]) + name).ljust(length, b'\0')
for i, k in enumerate([1, 0, 255]):
    put(16 + i, 0, bytes([k]) + b'CD001\x01')
put(16, 8, b'LUMA'.ljust(32) * 2)
put(16, 80, both(len(iso) // 2048))
put(16, 120, both(1, 'H') * 2 + both(2048, 'H') + both(10) + pack('<I', 20) + bytes(4) + pack('>I', 21))
r = record(22, 2048, b'\0', 2)
put(16, 156, r)
put(16, 190, b' ' * 623 + (b'0' * 16 + b'\0') * 4 + b'\1')
put(17, 7, b'EL TORITO SPECIFICATION')
put(17, 71, pack('<I', 19))
v = bytearray(b'\1\xef' + bytes(28) + b'\x55\xaa')
pack_into('<H', v, 28, -sum(unpack('<16H', v)) & 65535)
put(19, 0, v + pack('<B5xHI', 136, 16384, 24))
for i, e in enumerate('<>'):
    put(20 + i, 0, pack(e + 'BBIHxx', 1, 0, 22, 1))
put(22, 0, r + record(22, 2048, b'\1', 2) + record(19, 2048, b'BOOT.CAT;1') + record(24, len(fat), b'EFI.IMG;1'))
(out / ('Fault.iso' if probe else 'Isolation.iso' if userprobe else 'Luma-0.3.iso')).write_bytes(iso)
print('EFI', len(data), 'ISO', len(iso))
