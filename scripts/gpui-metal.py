"""Overlap device-only Metal work with AppKit startup in the staged GPUI 0.3.0."""
from pathlib import Path


def prepare(apple: Path, mac: Path):
    path = apple / 'src/metal_renderer.rs'
    code = path.read_text()
    fields = code[code.index('    path_tiles_pipeline_state:'):code.index('    depth_texture:')]
    names = ', '.join(field.split(':')[0].strip() for field in fields.splitlines())
    assert len(fields.splitlines()) == 11
    start = code.index('        #[cfg(feature = "runtime_shaders")]', code.index('    fn new_internal('))
    gpu = code.index('        // Shared memory', start)
    build = code.index('        let path_tiles_pipeline_state =', gpu)
    end = code.index('        let command_queue =', build)
    # The worker owns only Send-able Metal state. Layer, window, atlas and
    # command queue creation remain on GPUI's normal window creation thread.
    helper = '''
struct Prepared {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
''' + fields + '''
}

static STARTUP: Mutex<Option<std::thread::JoinHandle<Result<Prepared>>>> = Mutex::new(None);

pub fn prepare_first_window() {
    let mut slot = STARTUP.lock();
    if slot.is_none() {
        *slot = std::thread::Builder::new().name("metal-init".into()).spawn(|| {
            objc2::rc::autoreleasepool(|_| prepare(MetalRenderer::create_device()?))
        }).ok();
    }
}

fn prepare(device: Retained<ProtocolObject<dyn MTLDevice>>) -> Result<Prepared> {
''' + code[start:gpu] + code[build:end] + '''
    Ok(Prepared { device, ''' + names + ''' })
}
'''
    consume = '''
        let worker = STARTUP.lock().take();
        let prepared = worker.filter(|worker| worker.is_finished()).and_then(|worker| worker.join().ok()?.ok())
            .filter(|p| std::ptr::addr_eq(&*p.device, &*device));
        let Prepared { ''' + names + ''', .. } = match prepared {
            Some(ready) => ready,
            None => prepare(device.clone())?,
        };
'''
    path.write_text(code[:start] + consume + code[gpu:build] + code[end:] + helper)
    path = mac / 'src/platform.rs'
    code = path.read_text()
    marker = '    pub fn new(headless: bool) -> Self {'
    assert code.count(marker) == 1
    path.write_text(code.replace(marker, marker + '''
        if !headless {
            renderer::prepare_first_window();
        }'''))
