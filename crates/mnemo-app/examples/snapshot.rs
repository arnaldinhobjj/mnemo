//! Headless render check: draws the demo engine at several explode amounts, sliced open and
//! running, into PNG files.
//! Usage: cargo run -p mnemo-app --example snapshot -- <out_dir>
//!   [model.glb | palace | object | model [sample or file]]
//! `palace` renders the sample memory palace; `object` renders a single palace object (bed
//! covered in chocolate with a radio on top) close up; `model` renders the models written in
//! the tutor's own format (the samples, or one by name or file), still and running.

use iced::wgpu;
use mnemo_3d::maker::samples;
use mnemo_3d::{gltf_load, templates, Model, Pose, Scene, Sim};
use mnemo_app::model_view::Shot;
use mnemo_app::renderer::{
    fitted_camera, frame_parts, frame_parts_moved, staging, Backdrop, Frame, SceneRenderer,
};
use mnemo_app::viewer::CUT_PLANE;

const W: u32 = 960;
const H: u32 = 640;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Every palace object type on a 4 × 4 grid, without houses, to judge them close up. The
/// first is the bed covered in chocolate with a radio on top.
fn catalogue() -> mnemo_3d::AssemblySpec {
    use templates::{object_shapes, PalaceObject, BASES, COVERINGS, TOPPERS};
    let parts = (0..16)
        .map(|i| {
            let o = PalaceObject {
                title: format!("Object {i}"),
                base: BASES[i % BASES.len()].into(),
                covering: Some(COVERINGS[i % COVERINGS.len()].into()),
                on_top: Some(TOPPERS[i].into()),
                model: None,
            };
            let mut shapes = object_shapes(&o);
            for s in &mut shapes {
                s.position[0] += (i % 4) as f32 * 24.0;
                s.position[2] += (i / 4) as f32 * 24.0;
            }
            mnemo_3d::PartSpec {
                id: format!("o{i}"),
                name: o.title,
                description: String::new(),
                shape: None,
                shapes,
                position: [0.0; 3],
                rotation_deg: [0.0; 3],
                scale: 1.0,
                color: [0.8; 3],
                material: Default::default(),
                explode: Default::default(),
                motion: None,
                cutaway: false,
            }
        })
        .collect();
    mnemo_3d::AssemblySpec {
        name: "Palace objects".into(),
        parts,
        mechanism: None,
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| ".".into());
    let which = args.next();
    let prefix = match which.as_deref() {
        Some("palace") => "palace",
        Some("object") => "object",
        _ => "engine",
    };
    let scene = match which.as_deref() {
        Some("palace") => Scene::from_spec(&templates::palace(&templates::demo_houses()).0),
        Some("object") => Scene::from_spec(&catalogue()),
        Some("model") => Scene::from_spec(&templates::engine_demo()), // not drawn, see below
        Some(path) => gltf_load::load_glb_file(path).expect("load glb"),
        None => Scene::from_spec(&templates::engine_demo()),
    };
    std::fs::create_dir_all(&out).unwrap();

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .expect("no GPU adapter (install a Vulkan driver, e.g. mesa lavapipe)");
    println!("adapter: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        // Match the app: iced asks for a device with only two bind groups.
        required_limits: wgpu::Limits {
            max_bind_groups: 2,
            ..wgpu::Limits::downlevel_defaults()
        },
        ..Default::default()
    }))
    .unwrap();

    if which.as_deref() == Some("model") {
        return models(&out, args.next(), &device, &queue);
    }

    let mut renderer = SceneRenderer::new(&device, FORMAT);
    renderer.set_scene(&device, &scene, 1);

    let distance = scene.default_explode_distance();

    // Default view: from the timing end and the intake side (as the app opens).
    let (yaw, pitch) = (-0.75f32, 0.32f32);
    // (name, explode, selected part, yaw, pitch, zoom, crank angle, running, cutaway)
    for (name, t, selected, yaw, pitch, zoom, crank, running, cutaway) in [
        (
            "assembled",
            0.0f32,
            None,
            yaw,
            pitch,
            1.0f32,
            0.0f32,
            false,
            false,
        ),
        ("half", 0.5, None, yaw, pitch, 1.0, 0.0, false, false),
        (
            "exploded",
            1.0,
            Some(1usize),
            yaw,
            pitch,
            1.0,
            0.0,
            false,
            false,
        ),
        ("closeup", 0.0, None, -0.45, 0.25, 0.55, 0.0, false, false),
        ("rear", 0.0, None, 2.35, 0.3, 1.0, 0.0, false, false),
        ("cutaway", 0.0, None, -0.35, 0.18, 1.0, 0.0, false, true),
        ("running", 0.0, None, -0.35, 0.18, 1.0, 20.0, true, true),
        (
            "running_closeup",
            0.0,
            None,
            -0.2,
            0.12,
            0.6,
            200.0,
            true,
            true,
        ),
    ] {
        let pose = Pose {
            explode: t,
            distance,
            crank_deg: crank,
            running,
            cut: cutaway.then_some(CUT_PLANE),
        };
        let draws = frame_parts(&scene, &pose, None, selected);
        let cam = fitted_camera(&scene, t, distance, yaw, pitch, zoom, W as f32 / H as f32);
        let st = staging(&scene, t, distance);
        let frame = Frame {
            view: cam.view(),
            proj: cam.projection(W as f32 / H as f32),
            eye: cam.eye(),
            parts: &draws,
            viewport_size: (W, H),
            scene_centre: st.centre,
            scene_radius: st.radius,
            ground_y: st.ground_y,
            cut: pose.cut,
            backdrop: Default::default(),
        };
        renderer.update(&device, &queue, &frame);

        save(
            &device,
            &queue,
            &renderer,
            &format!("{out}/{prefix}_{name}.png"),
        );
    }
}

/// Draws the frame last given to `renderer` into a PNG file.
fn save(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &SceneRenderer, path: &str) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let mut enc = device.create_command_encoder(&Default::default());
    renderer.render(
        &mut enc,
        &view,
        (0.0, 0.0, W as f32, H as f32),
        (0, 0, W, H),
        Some(wgpu::Color {
            r: 0.004,
            g: 0.005,
            b: 0.008,
            a: 1.0,
        }),
    );
    let bytes_per_row = (W * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (bytes_per_row * H) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .unwrap();
    let data = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for row in 0..H {
        let s = (row * bytes_per_row) as usize;
        pixels.extend_from_slice(&data[s..s + (W * 4) as usize]);
    }
    drop(data);
    buf.unmap();

    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    let lit = pixels
        .chunks(4)
        .filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30)
        .count();
    println!("wrote {path} ({} lit pixels of {})", lit, W * H);
}

/// Made models as the board shows them: still, from behind, pulled apart, and part-way
/// through a run.
fn models(out: &str, which: Option<String>, device: &wgpu::Device, queue: &wgpu::Queue) {
    let list: Vec<(String, String)> = match which {
        None => samples::ALL
            .iter()
            .chain(&[("example", mnemo_3d::maker::EXAMPLE)])
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect(),
        Some(w) => match samples::ALL.iter().find(|(n, _)| *n == w) {
            Some((n, t)) => vec![(n.to_string(), t.to_string())],
            None => vec![(
                "model".into(),
                std::fs::read_to_string(&w).expect("a sample's name or a file"),
            )],
        },
    };
    let mut renderer = SceneRenderer::new(device, FORMAT);
    for (key, (name, text)) in list.iter().enumerate() {
        let model = match Model::parse(text) {
            Ok(m) => m,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        for p in &model.problems {
            println!("{name}: {p}");
        }
        let scene = model.scene();
        renderer.set_scene(device, &scene, key as u64);
        let (yaw, pitch) = model.view.unwrap_or((0.6, 0.34));
        let mut sim = Sim::new(&model);
        // (name, seconds into the run, pulled apart, turned, zoom)
        let mut shots = vec![
            ("still", 0.0, 0.0, 0.0, 1.0),
            ("close", 0.0, 0.0, 0.3, 0.55),
            ("back", 0.0, 0.0, 3.1, 1.0),
            ("apart", 0.0, 1.0, 0.0, 1.0),
        ];
        if model.can_run() {
            shots.extend([
                ("run1", 0.4, 0.0, 0.0, 1.0),
                ("run2", 1.3, 0.0, 0.0, 1.0),
                ("run3", 6.0, 0.0, 0.0, 1.0),
            ]);
        }
        for (shot, at, apart, turn, zoom) in shots {
            while sim.time() < at {
                sim.step(1.0 / 60.0);
            }
            let s = Shot::of(&sim, &scene, apart);
            let cam = s.camera(&scene, (yaw + turn, pitch, zoom), W as f32 / H as f32);
            let mut pose = s.pose;
            pose.cut = model.is_cut().then_some(CUT_PLANE);
            let parts = frame_parts_moved(&scene, &pose, sim.poses(), None, None);
            renderer.update(
                device,
                queue,
                &Frame {
                    view: cam.view(),
                    proj: cam.projection(W as f32 / H as f32),
                    eye: cam.eye(),
                    parts: &parts,
                    viewport_size: (W, H),
                    scene_centre: s.staging.centre,
                    scene_radius: s.staging.radius,
                    ground_y: s.staging.ground_y,
                    cut: pose.cut,
                    backdrop: Backdrop::STAGE,
                },
            );
            save(
                device,
                queue,
                &renderer,
                &format!("{out}/{name}_{shot}.png"),
            );
        }
    }
}
