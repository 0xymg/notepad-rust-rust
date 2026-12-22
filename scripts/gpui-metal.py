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

// The device is usable before the pipeline compilation finishes. Publish it
// separately so AppKit can build its layer, queue and atlas in parallel.
struct Startup {
    device: std::sync::mpsc::Receiver<Retained<ProtocolObject<dyn MTLDevice>>>,
    pipelines: std::sync::mpsc::Receiver<Prepared>,
}

static STARTUP: Mutex<Option<Startup>> = Mutex::new(None);

pub fn prepare_first_window() {
    let mut slot = STARTUP.lock();
    if slot.is_some() {
        return;
    }
    let (send_device, device) = std::sync::mpsc::channel();
    let (send_pipelines, pipelines) = std::sync::mpsc::channel();
    if std::thread::Builder::new().name("metal-init".into()).spawn(move || {
        objc2::rc::autoreleasepool(|_| {
            let Ok(device) = MetalRenderer::create_device() else { return };
            let _ = send_device.send(device.clone());
            if let Ok(ready) = prepare(device) {
                let _ = send_pipelines.send(ready);
            }
        });
    }).is_ok() {
        *slot = Some(Startup { device, pipelines });
    }
}

fn prepare(device: Retained<ProtocolObject<dyn MTLDevice>>) -> Result<Prepared> {
''' + code[start:gpu] + code[build:end] + '''
    Ok(Prepared { device, ''' + names + ''' })
}
'''
    consume = '''
        // Try only after all other renderer setup. Never block AppKit on a
        // worker that might itself need a main-thread platform service.
        let prepared = STARTUP.lock().take()
            .and_then(|worker| worker.pipelines.try_recv().ok())
            .filter(|p| std::ptr::addr_eq(&*p.device, &*device));
        if std::env::var_os("NRR_TRACE_STARTUP").is_some() {
            eprintln!("nrr metal pipelines reused={}", prepared.is_some());
        }
        let Prepared { ''' + names + ''', .. } = match prepared {
            Some(ready) => ready,
            None => prepare(device.clone())?,
        };
'''
    # Only the first window consumes the early device. Preserve the device
    # choice and synchronous fallback for other renderers and GPU changes.
    device = '        let device = Self::create_device()?;'
    first = code.index(device, code.index('impl MetalRenderer {'))
    assert first < start
    use_device = """
        let early_device = STARTUP.lock().as_ref()
            .and_then(|worker| worker.device.try_recv().ok());
        let device = match early_device {
            Some(device) => device,
            None => Self::create_device()?,
        };"""
    finish = code.index('        Ok(Self {', end)
    assert 'let core_video_texture_cache =' in code[end:finish]
    path.write_text(code[:first] + use_device + code[first + len(device):start]
                    + code[gpu:build] + code[end:finish] + consume + code[finish:] + helper)
    path = mac / 'src/platform.rs'
    code = path.read_text()
    marker = '    pub fn new(headless: bool) -> Self {'
    assert code.count(marker) == 1
    path.write_text(code.replace(marker, marker + '''
        if !headless {
            renderer::prepare_first_window();
        }'''))
