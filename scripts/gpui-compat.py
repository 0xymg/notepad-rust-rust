"""Generate isolated path overrides for the locked GPUI release on Rust 1.95."""
import os
import runpy
from pathlib import Path
import shutil

root = Path(__file__).resolve().parents[1]
stage = root / 'target' / 'gpui-compat'
registry = Path(os.environ.get('CARGO_HOME', Path.home()/'.cargo')) / 'registry/src'
stage.mkdir(parents=True, exist_ok=True)
patch = []
metal = Path(__file__).with_name('gpui-metal.py')
parallel_metal = os.environ.get('RSPAD_PARALLEL_METAL', '1') == '1'
marker = stage/'metal.ready'
for name in ['gpui', 'gpui_platform_apple', 'gpui_platform_macos']:
    package = name + '-0.3.0'
    src = next(registry.glob('index.crates.io-*/' + package), None)
    if src is None:
        raise SystemExit('Missing ' + package + '. Run the targeted cargo fetch first.')
    dest = stage / name
    # The Apple build script checks ../gpui/src/gpui.rs before invoking
    # cross-platform cargo metadata. Keep the two unbundled crates adjacent.
    signature = Path(__file__).read_bytes() + (metal.read_bytes() if name != 'gpui' and parallel_metal else b'')
    if not (dest/'.ready').exists() or (dest/'.ready').read_bytes() != signature:
        marker.unlink(missing_ok=True)
        (dest/'.ready').unlink(missing_ok=True)
        shutil.copytree(src, dest, dirs_exist_ok=True)
        # copytree preserves registry timestamps. Cargo must see a fresh
        # source when switching back to synchronous Metal.
        if name == 'gpui_platform_apple':
            (dest/'src/metal_renderer.rs').touch()
        if name == 'gpui_platform_macos':
            (dest/'src/platform.rs').touch()
        if name == 'gpui':
            code = dest/'src/app.rs'
            text = code.read_text()
            assert 'mem::{self, DropGuard},' in text
            text = text.replace('mem::{self, DropGuard},', 'mem,')
            text = text.replace("DropGuard::new((lease, app)", "scopeguard::guard((lease, app)")
            pos = text.index('/// A mutable reference to an entity owned by GPUI')
            code.write_text(text[:pos] + 'use scopeguard::ScopeGuard as DropGuard;\n\n' + text[pos:])
            with (dest/'Cargo.toml').open('a') as f:
                f.write('\n[dependencies.scopeguard]\nversion = "1.2"\n')
        if name == 'gpui_platform_apple':
            code = dest/'build.rs'
            text = code.read_text()
            start = text.index('        let output = Command::new("xcrun")')
            end = text.index('        // Nothing reads the .air intermediate',start)
            text = text[:start] + """
        println!("cargo:rerun-if-env-changed=RSPAD_METAL");
        let compiler = env::var_os("RSPAD_METAL").expect("missing Metal compiler");
        let _ = (sdk, air_output_path);
        let output = Command::new(compiler)
            .current_dir(&out_dir)
            .arg(format!("-fmodules-cache-path={}", out_dir.join("module-cache").display()))
            .args([minimum_version_argument, "-MO", "-include"])
            .arg(header_path)
            .arg(&staged_shader_path)
            .arg("-o").arg(metallib_output_path)
            .output().expect("launch Metal compiler");
        if !output.status.success() {
            eprintln!("{}",String::from_utf8_lossy(&output.stderr));
            process::exit(1);
        }
""" + text[text.index('\n    }',end):]
            code.write_text(text)
        if name == 'gpui_platform_macos':
            code = dest/'src/window.rs'
            text = code.read_text()
            assert text.count('.map_or_default(') == 3
            code.write_text(text.replace('.map_or_default(', '.map_or_else(Default::default, '))
            manifest = dest/'Cargo.toml'
            # The Kit forwards runtime_shaders unconditionally. Compile Metal at build time.
            manifest.write_text(manifest.read_text().replace('runtime_shaders = ["gpui_platform_apple/runtime_shaders"]','runtime_shaders = []'))
        (dest/'.ready').write_bytes(signature)
    patch.append(f'{name} = {{ path = "{dest}" }}')
(stage/'config.toml').write_text('[patch.crates-io]\n'+'\n'.join(patch)+'\n')

if parallel_metal and not marker.exists():
    for name in ['gpui_platform_apple', 'gpui_platform_macos']:
        # Regenerate from the original for idempotent interrupted builds.
        filename = 'metal_renderer.rs' if name.endswith('apple') else 'platform.rs'
        source = next(registry.glob(f'index.crates.io-*/{name}-0.3.0/src/{filename}'))
        shutil.copyfile(source, stage/name/'src'/filename)
    runpy.run_path(str(metal))['prepare'](stage/'gpui_platform_apple',stage/'gpui_platform_macos')
    marker.touch()
