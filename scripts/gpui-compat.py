"""Generate isolated path overrides for the locked GPUI release on Rust 1.95."""
import os
import runpy
from pathlib import Path
import shutil
import subprocess

root = Path(__file__).resolve().parents[1]
stage = root / 'target' / 'gpui-compat'
registry = Path(os.environ.get('CARGO_HOME', Path.home()/'.cargo')) / 'registry/src'
stage.mkdir(parents=True, exist_ok=True)
patch = []
metal = Path(__file__).with_name('gpui-metal.py')
parallel_metal = os.environ.get('RSPAD_PARALLEL_METAL', '1') == '1'
marker = stage/'metal.ready'
patches = {
    'gpui_platform_macos': ['gpui_platform_macos-input.patch'],
    'gpui_platform_linux': ['gpui_platform_linux.patch'],
    # The second one keeps unchanged lines of a text out of the accessibility update.
    'gpui': ['gpui-input.patch', 'gpui-a11y.patch'],
}
patches = {crate: [Path(__file__).with_name('patches')/name for name in names]
           for crate, names in patches.items()}


def apply_patches(crate):
    # Apply only to a freshly staged crate, never to the Cargo registry.
    for path in patches[crate]:
        subprocess.run(['/usr/bin/patch', '-f', '-s', '-F0', '-p2'], cwd=stage/crate,
                       input=path.read_bytes(), check=True)


# Every system stages all of them, because one lockfile describes all systems.
for name in ['gpui', 'gpui_platform_apple', 'gpui_platform_macos', 'gpui_platform_linux']:
    package = name + '-0.3.0'
    src = next(registry.glob('index.crates.io-*/' + package), None)
    if src is None:
        raise SystemExit('Missing ' + package + '. Run the targeted cargo fetch first.')
    dest = stage / name
    # The Apple build script checks ../gpui/src/gpui.rs before invoking
    # cross-platform cargo metadata. Keep the two unbundled crates adjacent.
    signature = Path(__file__).read_bytes() + (metal.read_bytes() if name.endswith(('apple', 'macos')) and parallel_metal else b'')
    signature += b''.join(path.read_bytes() for path in patches.get(name, []))
    if not (dest/'.ready').exists() or (dest/'.ready').read_bytes() != signature:
        marker.unlink(missing_ok=True)
        # A patch can add files, which must not be there twice.
        shutil.rmtree(dest, ignore_errors=True)
        shutil.copytree(src, dest)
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
        if name == 'gpui':
            # Scope writing direction to one synchronous editor layout. Include it
            # in both cache keys so the same text can appear in different panes.
            with (dest/'src/gpui.rs').open('a') as out:
                out.write("""
std::thread_local! {
    static NRR_RTL: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}
/// Base paragraph direction for the current text shaping call.
pub fn nrr_rtl() -> Option<bool> { NRR_RTL.get() }
/// Restore the previous direction even when layout unwinds.
pub fn nrr_with_direction<T>(rtl: Option<bool>, shape: impl FnOnce() -> T) -> T {
    let _reset = scopeguard::guard(NRR_RTL.replace(rtl), |old| NRR_RTL.set(old));
    shape()
}
""")
            layout = dest/'src/text_system/line_layout.rs'
            text = layout.read_text()
            assert text.count('let key = &CacheKeyRef {') == 2
            assert text.count('let key = Arc::new(CacheKey {') == 2
            for key in ['let key = &CacheKeyRef {', 'let key = Arc::new(CacheKey {']:
                text = text.replace(key, key+'\n            nrr_rtl: crate::nrr_rtl(),')
            for key in ['struct CacheKey {', "struct CacheKeyRef<'a> {"]:
                text = text.replace(key, key+'\n    nrr_rtl: Option<bool>,')
            layout.write_text(text.replace('text: &self.text,\n            font_size: self.font_size,',
                'text: &self.text,\n            nrr_rtl: self.nrr_rtl,\n            font_size: self.font_size,'))
        if name == 'gpui_platform_apple':
            apple = dest/'src/text_system.rs'
            text = apple.read_text()
            text = text.replace('FxHashMap<(FontId, Pixels), TabParagraphStyle>',
                                'FxHashMap<(FontId, Pixels, Option<bool>), TabParagraphStyle>')
            text = text.replace('.entry((first_run.font_id, font_size))',
                                '.entry((first_run.font_id, font_size, gpui::nrr_rtl()))')
            text = text.replace('.get(&(font_id, font_size))', '.get(&(font_id, font_size, None))')
            anchor = '                    let settings = ['
            assert text.count(anchor) == 1
            apple.write_text(text.replace(anchor, """
                    use objc2_core_text::CTWritingDirection;
                    let direction = match gpui::nrr_rtl() {
                        Some(true) => CTWritingDirection::RightToLeft,
                        Some(false) => CTWritingDirection::LeftToRight,
                        None => CTWritingDirection::Natural,
                    };
                    let settings = [
                        CTParagraphStyleSetting {
                            spec: CTParagraphStyleSpecifier::BaseWritingDirection,
                            valueSize: std::mem::size_of_val(&direction),
                            value: NonNull::from(&direction).cast(),
                        },"""))
        if name == 'gpui_platform_macos':
            code = dest/'src/window.rs'
            text = code.read_text()
            assert text.count('.map_or_default(') == 3
            code.write_text(text.replace('.map_or_default(', '.map_or_else(Default::default, '))
            manifest = dest/'Cargo.toml'
            # The Kit forwards runtime_shaders unconditionally. Compile Metal at build time.
            manifest.write_text(manifest.read_text().replace('runtime_shaders = ["gpui_platform_apple/runtime_shaders"]','runtime_shaders = []'))
        if name in ('gpui', 'gpui_platform_linux') or (name == 'gpui_platform_macos' and not parallel_metal):
            apply_patches(name)
        (dest/'.ready').write_bytes(signature)
    patch.append(f'{name} = {{ path = "{dest}" }}')
(stage / os.environ.get("NRR_PATCH_CONFIG", "config.toml")).write_text('[patch.crates-io]\n'+'\n'.join(patch)+'\n')

if parallel_metal and not marker.exists():
    for name in ['gpui_platform_apple', 'gpui_platform_macos']:
        # Regenerate from the original for idempotent interrupted builds.
        filename = 'metal_renderer.rs' if name.endswith('apple') else 'platform.rs'
        source = next(registry.glob(f'index.crates.io-*/{name}-0.3.0/src/{filename}'))
        shutil.copyfile(source, stage/name/'src'/filename)
    runpy.run_path(str(metal))['prepare'](stage/'gpui_platform_apple',stage/'gpui_platform_macos')
    # Metal preparation restores the original platform.rs before editing it.
    apply_patches('gpui_platform_macos')
    marker.touch()
