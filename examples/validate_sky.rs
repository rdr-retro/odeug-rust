//! Diagnóstico temporal de nubes; no forma parte del juego.

use glam::Vec3;
use odeug_rust::camera::Camera;
use odeug_rust::engine::Engine;
use odeug_rust::time::TimeSystem;
use odeug_rust::world::sky_renderer::{CloudRenderer, SkyRenderer};

fn read(width: i32, height: i32) -> Vec<u8> {
    let mut pixels = vec![0_u8; (width * height * 4) as usize];
    unsafe {
        gl::ReadPixels(
            0,
            0,
            width,
            height,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            pixels.as_mut_ptr().cast(),
        );
    }
    pixels
}

fn delta(a: &[u8], b: &[u8], width: i32, x: i32, y: i32) -> u8 {
    let o = ((y * width + x) * 4) as usize;
    (0..3)
        .map(|c| (a[o + c] as i32 - b[o + c] as i32).abs())
        .max()
        .unwrap_or(0) as u8
}

fn check(label: &str) {
    unsafe {
        let error = gl::GetError();
        if error != gl::NO_ERROR {
            println!("GL error 0x{error:x} tras {label}");
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut engine = Engine::new("odeug cloud check", 960, 540)?;
    let sky = SkyRenderer::new()?;
    let mut clouds = CloudRenderer::new(sky.resources())?;
    let mut time = TimeSystem::new(42);
    time.set_time(time.config().ticks_per_day / 4);

    let width = 960;
    let height = 540;

    for _ in 0..600 {
        clouds.update(0.05, 0.0);
    }

    let cameras = [
        ("horizonte", 0.0_f32),
        ("-10", -10.0),
        ("-25", -25.0),
        ("-45", -45.0),
        ("+10", 10.0),
    ];

    for (label, pitch) in cameras {
        let camera = Camera::new(Vec3::new(0.0, 70.0, 0.0), 0.0, pitch);
        unsafe {
            gl::ClearColor(0.0, 0.0, 0.0, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
        }
        sky.render(&camera, 960.0 / 540.0, &time);
        check("sky");
        let before = read(width, height);
        check("read antes");
        clouds.render(&camera, 960.0 / 540.0, [1.0; 3], 0.0, &time);
        check("clouds");
        let after = read(width, height);
        check("read despues");

        println!("=== {label} pitch {pitch} ===    (fila 0 = arriba)");
        let cols = 78;
        let rows = 28;
        for row in 0..rows {
            let y0 = height - (row + 1) * height / rows;
            let y1 = (height - row * height / rows).max(y0 + 1);
            let mut line = String::new();
            for col in 0..cols {
                let x0 = col * width / cols;
                let x1 = ((col + 1) * width / cols).max(x0 + 1);
                let mut total = 0_u64;
                let mut hits = 0_u64;
                for y in y0..y1 {
                    for x in x0..x1 {
                        if delta(&before, &after, width, x, y) > 40 {
                            hits += 1;
                        }
                        total += 1;
                    }
                }
                let ratio = hits as f64 / total.max(1) as f64;
                line.push(match ratio {
                    r if r > 0.85 => '#',
                    r if r > 0.55 => '*',
                    r if r > 0.25 => 'o',
                    r if r > 0.05 => '.',
                    _ => ' ',
                });
            }
            let n = ((height / rows) * width).max(1) as f64;
            let mut hits = 0_u64;
            for y in y0..y1 {
                for x in 0..width {
                    if delta(&before, &after, width, x, y) > 40 {
                        hits += 1;
                    }
                }
            }
            println!(
                "{:>2} |{}| {:4.0}%",
                rows - row,
                line,
                hits as f64 * 100.0 / n
            );
        }
    }

    unsafe {
        gl::Finish();
    }
    engine.present();
    Ok(())
}
