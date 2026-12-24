//! Renders a 24-bit WAV (first channel) through every factory preset, for listening and for comparing
//! with the ear test's clips:
//!   cargo run --release --example render -- in.wav out_dir
use std::time::Instant;
use weird_fuzz::fuzz::Engine;
use weird_fuzz::presets::{controls, FACTORY};

fn read(path: &str) -> (Vec<f32>, u32) {
    let b = std::fs::read(path).expect("read");
    let ch = u16::from_le_bytes(b[22..24].try_into().unwrap()) as usize;
    let sr = u32::from_le_bytes(b[24..28].try_into().unwrap());
    assert_eq!(u16::from_le_bytes(b[34..36].try_into().unwrap()), 24);
    let mut i = 12;
    while &b[i..i + 4] != b"data" {
        i += 8 + u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
    }
    let s: Vec<f32> = b[i + 8..].chunks_exact(3).map(|c| (((c[2] as i8 as i32) << 16) | ((c[1] as i32) << 8) | c[0] as i32) as f32 / 8_388_608.).collect();
    (s.chunks_exact(ch).map(|f| f[0]).collect(), sr)
}

fn write(path: &str, x: &[f32], sr: u32) {
    let n = (x.len() * 4) as u32;
    let mut o = Vec::new();
    o.extend(b"RIFF");
    o.extend((36 + n).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(3u16.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(sr.to_le_bytes());
    o.extend((sr * 4).to_le_bytes());
    o.extend(4u16.to_le_bytes());
    o.extend(32u16.to_le_bytes());
    o.extend(b"data");
    o.extend(n.to_le_bytes());
    x.iter().for_each(|v| o.extend(v.to_le_bytes()));
    std::fs::write(path, o).expect("write");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (x, sr) = read(&a[1]);
    std::fs::create_dir_all(&a[2]).unwrap();
    let lat = Engine::latency_for(sr as f32);
    for (k, q) in FACTORY.iter().enumerate() {
        let (mut e, c) = (Engine::new(sr as f32), controls(q));
        e.settle(&c);
        let t = Instant::now();
        // The input twice: the first pass lets the level match learn, the second is kept.
        let mut y: Vec<f32> = x.iter().chain(&x).chain(std::iter::repeat(&0.).take(lat + sr as usize)).map(|s| e.process([*s; 2], 2, &c)[0]).collect();
        let cpu = t.elapsed().as_secs_f32() / (y.len() as f32 / sr as f32) * 100.;
        y.drain(..x.len() + lat);
        write(&format!("{}/{:02} {}.wav", a[2], k + 1, q.name), &y, sr);
        println!("{:02} {:20} {:.1} % of real time (stereo)", k + 1, q.name, cpu);
    }
}
