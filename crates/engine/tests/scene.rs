//! A three.js scene in its helper process on wgpu's frames:`scenes/Test_Scene.three.js` comes
//! back drawn, upright and with its inputs; a scene that cannot run says why. The test binary is its
//! own helper (`serve_if_asked`), as the app is.
//!
//! `FRAKTVLIZER_SCENE=<file.three.js>` draws that one too, at `FRAKTVLIZER_FFGL_SIZE` (1920x1080),
//! says how long its frames take, and saves pictures of it into `FRAKTVLIZER_SCENE_OUT`:
//! `cargo test --release -p engine --test scene`.

fn main() {
    engine::ffgl::serve_if_asked();
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    scenes::run();
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod scenes {
    use engine::ffgl::{Health, Helper, ParamKind, PluginKind};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    pub fn run() {
        let gpu = engine::Gpu::open();
        a_scene_draws_upright_with_its_inputs(&gpu);
        a_scene_cannot_draw_from_memory_in_no_buffer(&gpu);
        a_scene_that_cannot_run_says_why(&gpu);
        a_late_scene_is_stopped_only_on_an_output(&gpu);
        if let Some(file) = std::env::var_os("FRAKTVLIZER_SCENE") {
            draw_and_time(&gpu, Path::new(&file));
        }
        println!("scene: all passed");
    }

    /// A helper for `file` that a busy computer's late frames don't stop.
    fn patient(file: &Path) -> Result<Helper, String> {
        let mut helper = Helper::start(file)?;
        helper.be_patient();
        Ok(helper)
    }

    /// Every frame past the budget: an output's helper stops it, a thumbnail's draws on.
    fn a_late_scene_is_stopped_only_on_an_output(gpu: &engine::Gpu) {
        let file = std::env::temp_dir().join(format!("Late {}.three.js", std::process::id()));
        let source = "export function create() {} export function render() {} \
             export function update() { const end = Date.now() + 40; while (Date.now() < end) {} }";
        std::fs::write(&file, source).unwrap();
        let mut output = Helper::start(&file).expect("the scene starts");
        frames(gpu, &mut output, (64, 64), &[], 0.0, 6);
        assert!(matches!(output.health(), Health::Stopped(why) if why.contains("longer than a frame")), "{:?}", output.health());
        let mut picture = patient(&file).expect("the scene starts");
        frames(gpu, &mut picture, (64, 64), &[], 0.0, 6);
        assert_eq!(picture.health(), &Health::Running);
        std::fs::remove_file(&file).unwrap();
        println!("scene: a late one stopped on an output, not in a thumbnail");
    }

    /// Runs frames at `time` until `count` more are finished or the scene stops; each one's time.
    fn frames(gpu: &engine::Gpu, helper: &mut Helper, size: (u32, u32), values: &[f32], time: f64, count: u64) -> Vec<Duration> {
        let (until, start) = (helper.finished + count, Instant::now());
        let mut times = Vec::new();
        let (mut sent, mut finished) = (Instant::now(), helper.finished);
        while helper.finished < until && *helper.health() == Health::Running {
            assert!(start.elapsed() < Duration::from_secs(20), "the scene never drew");
            helper.poll(&gpu.device);
            if helper.finished > finished {
                finished = helper.finished;
                times.push(sent.elapsed());
            }
            if helper.input(&gpu.device, size.0, size.1).is_some() {
                engine::submit(&gpu.queue, []);
                helper.copied(&gpu.queue, values.to_vec(), time + times.len() as f64 / 60.0, 120.0, 0.0);
                sent = Instant::now();
            }
            let _ = gpu.device.poll(wgpu::PollType::Poll);
            std::thread::sleep(Duration::from_micros(200));
        }
        times
    }

    fn a_scene_draws_upright_with_its_inputs(gpu: &engine::Gpu) {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scenes/Test_Scene.three.js");
        let mut helper = patient(&file).expect("the scene starts");
        let info = helper.info.clone();
        assert_eq!((info.name.as_str(), info.kind), ("Test Scene", PluginKind::Source));
        let kinds: Vec<_> = info.params.iter().map(|param| (param.name.as_str(), param.kind.clone(), param.default)).collect();
        assert_eq!(
            kinds,
            [
                ("Blue", ParamKind::Number { min: 0.0, max: 2.0 }, 0.5),
                ("shown", ParamKind::Toggle, 1.0),
                ("mode", ParamKind::Choice { names: vec!["One".into(), "Three".into()], values: vec![1.0, 3.0] }, 1.0),
                ("tint", ParamKind::Unsupported(0), 0.0),
            ]
        );
        // a second size draws as the first did: the canvas is made anew under the scene
        for size in [(256, 128), (512, 256)] {
            for (values, want) in [
                ([0.5, 1.0, 1.0, 0.0], [1.0, 0.0, 0.5, 1.0]),
                ([1.0, 1.0, 1.0, 0.0], [1.0, 0.0, 1.0, 1.0]),
                ([1.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0]),
                ([1.0, 0.0, 1.0, 0.0], [0.0; 4]),
            ] {
                frames(gpu, &mut helper, size, &values, 0.0, 4);
                assert_eq!(helper.health(), &Health::Running);
                let pixels = read(gpu, helper.output().expect("a picture"));
                // the middle of the quarter `x`, `y`
                let row = |y: u32| (size.1 / 4 + y * size.1 / 2) * size.0;
                let pixel = |x: u32, y: u32| pixels[(row(y) + size.0 / 4 + x * size.0 / 2) as usize];
                let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
                assert!(close(pixel(0, 0), want), "{size:?} {values:?}: {:?}, not {want:?}", pixel(0, 0));
                for (x, y) in [(1, 0), (0, 1), (1, 1)] {
                    assert!(close(pixel(x, y), [0.0; 4]), "{size:?} {values:?}: quarter {x} {y} holds {:?}", pixel(x, y));
                }
            }
        }
        println!("scene: drawn upright, at two sizes, with its inputs");
    }

    /// Vertices and indices "at" an address with no buffer bound: a core context refuses both, a
    /// compatibility one would read there and end the helper.
    fn a_scene_cannot_draw_from_memory_in_no_buffer(gpu: &engine::Gpu) {
        let file = std::env::temp_dir().join(format!("Address {}.three.js", std::process::id()));
        let source = "export function create({ THREE, renderer }) { \
             const scene = new THREE.Scene(); scene.add(new THREE.Mesh(new THREE.PlaneGeometry(), new THREE.MeshBasicMaterial())); \
             return { scene, renderer, camera: new THREE.Camera() }; } \
             export function update() {} \
             export function render({ scene, renderer, camera }) { renderer.render(scene, camera); const gl = renderer.getContext(); \
             gl.bindVertexArray(gl.createVertexArray()); gl.bindBuffer(gl.ARRAY_BUFFER, null); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null); \
             gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 4096); gl.drawArrays(gl.TRIANGLES, 0, 3); \
             gl.drawElements(gl.TRIANGLES, 3, gl.UNSIGNED_SHORT, 4096); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); \
             gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array([0, 1, 2]), gl.STATIC_DRAW); \
             gl.drawElements(gl.TRIANGLES, 3, gl.UNSIGNED_SHORT, 0); }";
        std::fs::write(&file, source).unwrap();
        let mut helper = patient(&file).expect("the scene starts");
        frames(gpu, &mut helper, (64, 64), &[], 0.0, 4);
        assert_eq!(helper.health(), &Health::Running);
        std::fs::remove_file(&file).unwrap();
        println!("scene: nothing drawn from memory in no buffer");
    }

    fn a_scene_that_cannot_run_says_why(gpu: &engine::Gpu) {
        let folder = std::env::temp_dir().join(format!("fraktvlizer-scenes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let rest = "export function update() {} export function render() {}";
        let shader = "const s = new THREE.Scene(); s.add(new THREE.Mesh(new THREE.PlaneGeometry(), \
                      new THREE.ShaderMaterial({ fragmentShader: 'void main() { nonsense; }' }))); renderer.render(s, new THREE.Camera());";
        for (source, why) in [
            ("export const x = ;".to_string(), "Unexpected token"),
            ("import { x } from 'https://example.com/x.js';".into(), "only 'three' comes with the app"),
            ("export const inputs = [];".into(), "exports no create()"),
            (format!("export function create() {{ return fetch('https://example.com'); }} {rest}"), "fetch is not defined"),
            (format!("export async function create() {{ throw new Error('no good'); }} {rest}"), "no good"),
            (format!("export function create({{ THREE, renderer }}) {{ {shader} }} {rest}"), "a shader does not compile"),
            (
                format!(
                    "export function create({{ renderer }}) {{ const gl = renderer.getContext(); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 4096, 4096, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4)); }} {rest}"
                ),
                "smaller than its size",
            ),
        ] {
            let file: PathBuf = folder.join("Broken.three.js");
            std::fs::write(&file, &source).unwrap();
            let said = match patient(&file) {
                Err(said) => said,
                Ok(mut helper) => {
                    frames(gpu, &mut helper, (64, 64), &[], 0.0, 4);
                    match helper.health() {
                        Health::Stopped(said) => said.clone(),
                        Health::Running => panic!("still running: {source}"),
                    }
                }
            };
            assert!(said.contains(why), "{source}\nsaid {said:?}, not {why:?}");
            println!("scene: refused: {said}");
        }
        // one that never comes back is given up on, wherever it hangs, and its helper killed
        let folder = &folder;
        std::thread::scope(|threads| {
            for (place, source) in [
                ("Load", "for (;;) {}".to_string()),
                ("Create", format!("export function create() {{ for (;;) {{}} }} {rest}")),
                ("Update", "export function create() {} export function update() { for (;;) {} } export function render() {}".into()),
            ] {
                threads.spawn(move || {
                    let file = folder.join(format!("{place}.three.js"));
                    std::fs::write(&file, &source).unwrap();
                    let start = Instant::now();
                    let said = match Helper::start(&file) {
                        Err(said) => said,
                        Ok(mut helper) => {
                            frames(gpu, &mut helper, (64, 64), &[], 0.0, 4);
                            format!("{:?}", helper.health())
                        }
                    };
                    assert!(!said.contains("Running"), "{source}");
                    println!("scene: endless {place} given up on after {:?}: {said}", start.elapsed());
                });
            }
        });
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn draw_and_time(gpu: &engine::Gpu, file: &Path) {
        let size = std::env::var("FRAKTVLIZER_FFGL_SIZE").unwrap_or_else(|_| "1920x1080".into());
        let size: (u32, u32) = size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).expect("a size as 1280x720");
        let start = Instant::now();
        let mut helper = Helper::start(file).expect("the scene starts");
        println!("scene: {} loaded in {:?}: {:?}", helper.info.name, start.elapsed(), helper.info.params);
        let values: Vec<f32> = helper.info.params.iter().map(|param| param.default).collect();
        for second in [0.0, 5.0, 12.0, 20.0, 40.0] {
            let mut times = frames(gpu, &mut helper, size, &values, second, 60);
            assert_eq!(helper.health(), &Health::Running);
            let first = times[0];
            times.sort();
            println!("scene: at {second} s: median {:?}, worst {:?}, first {first:?}", times[times.len() / 2], times[times.len() - 1]);
            if let Some(out) = std::env::var_os("FRAKTVLIZER_SCENE_OUT") {
                let pixels = read(gpu, helper.output().expect("a picture"));
                let bytes: Vec<u8> = pixels.iter().flatten().map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
                engine::save_picture(&Path::new(&out).join(format!("scene-{second}.png")), size, &bytes).unwrap();
            }
        }
    }

    fn read(gpu: &engine::Gpu, texture: &wgpu::Texture) -> Vec<[f32; 4]> {
        let size = texture.size();
        let bytes_per_row = size.width * 8;
        assert_eq!(bytes_per_row % 256, 0, "rows must be whole 256-byte steps");
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene test read"),
            size: u64::from(bytes_per_row * size.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("scene test read") });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
            },
            size,
        );
        engine::submit(&gpu.queue, [encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU");
        let bytes = buffer.slice(..).get_mapped_range().expect("mapped").to_vec();
        bytes.as_chunks::<8>().0.iter().map(|p| std::array::from_fn(|c| from_half(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]])))).collect()
    }

    fn from_half(bits: u16) -> f32 {
        let mantissa = f32::from(bits & 0x3ff) / 1024.0;
        match (bits >> 10) & 0x1f {
            0 => mantissa / 16384.0,
            exponent => (1.0 + mantissa) * 2f32.powi(i32::from(exponent) - 15),
        }
    }
}
