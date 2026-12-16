//! Headless Vulkan backend probe: reports the chosen adapter, then
//! renders a synthetic textured quad for a fixed number of offscreen
//! frames and prints timing. This is NOT a game FPS measurement (no
//! window, no world, no HUD — see docs/modresearch/vulkan-backend.md);
//! it proves the backend constructs and presents frames on the host
//! GPU/driver, or prints the fallback error when no Vulkan adapter
//! is usable.
//!
//! Run: `cargo run --offline -p mc189-render --example vulkan_probe`
//! Exit codes: 0 = frames rendered, 2 = no Vulkan adapter / device
//! failure (the exact fallback a host would catch).

use mc189_render::{
    AtlasImage, Camera, Environment, Lightmap16, Mesh, RenderError, RenderLayer, Renderer, Vertex,
    VulkanRenderer,
};
use std::time::Instant;

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(code) => std::process::exit(code),
    }
}

fn run() -> Result<i32, i32> {
    match VulkanRenderer::new_headless() {
        Ok(mut renderer) => {
            let info = renderer.adapter_info();
            println!(
                "vulkan_probe: adapter name={:?} device_type={:?} driver={:?} backend={:?} format={:?}",
                info.name,
                info.device_type,
                info.driver,
                info.backend,
                renderer.color_format()
            );
            renderer.set_atlas(&AtlasImage {
                width: 16,
                height: 16,
                pixels: [200, 120, 40, 255].repeat(16 * 16),
            });
            renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));
            renderer.resize(640, 360);
            let quad = Mesh::new(
                vec![
                    Vertex::new(
                        [-24.0, -13.5, 40.0],
                        [255, 255, 255, 255],
                        [0, 0],
                        [15, 15],
                        [0, 0, 1],
                    ),
                    Vertex::new(
                        [24.0, -13.5, 40.0],
                        [255, 255, 255, 255],
                        [65535, 0],
                        [15, 15],
                        [0, 0, 1],
                    ),
                    Vertex::new(
                        [24.0, 13.5, 40.0],
                        [255, 255, 255, 255],
                        [65535, 65535],
                        [15, 15],
                        [0, 0, 1],
                    ),
                    Vertex::new(
                        [-24.0, 13.5, 40.0],
                        [255, 255, 255, 255],
                        [0, 65535],
                        [15, 15],
                        [0, 0, 1],
                    ),
                ],
                vec![0, 1, 2, 0, 2, 3],
            );
            let cam = Camera::default();
            let env = Environment::default();
            // Warmup (pipeline/shader compile, first uploads).
            for _ in 0..5 {
                renderer.begin_frame(&cam, &env);
                renderer.draw_mesh(&quad, RenderLayer::Solid);
                renderer.present();
            }
            const FRAMES: u64 = 120;
            let start = Instant::now();
            for _ in 0..FRAMES {
                renderer.begin_frame(&cam, &env);
                renderer.draw_mesh(&quad, RenderLayer::Solid);
                renderer.present();
            }
            let elapsed = start.elapsed();
            let presented = renderer.frames_presented();
            println!(
                "vulkan_probe: presented={presented} timed_frames={FRAMES} elapsed={elapsed:?} \
                 mean_ms={:.3} (offscreen synthetic quad, NOT spawn FPS)",
                elapsed.as_secs_f64() * 1000.0 / FRAMES as f64
            );
            Ok(0)
        }
        Err(RenderError::NoVulkanAdapter) => {
            eprintln!(
                "vulkan_probe: no usable Vulkan adapter on this machine; a host would fall back to opengl"
            );
            Err(2)
        }
        Err(e) => {
            eprintln!(
                "vulkan_probe: backend creation failed: {e}; a host would fall back to opengl"
            );
            Err(2)
        }
    }
}
