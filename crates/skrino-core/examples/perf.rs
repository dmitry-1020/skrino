//! Repeatable CPU and memory workloads, using synthetic images only.
//! cargo run --release -p skrino-core --example perf -- plain|crop|arrow|blur|history
use image::{Rgba, RgbaImage};
use skrino_core::render::{RenderOptions, render_document};
use skrino_core::{Annotation, ArrowHead, Color, Document, Point, Rect, Style};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let mode = std::env::args().nth(1).expect("specify workload");
    let style = Style {
        color: Color::rgb(190, 10, 20),
        thickness: 4.0,
    };
    if mode == "history" {
        let mut doc = Document::new(RgbaImage::new(1, 1));
        let start = Instant::now();
        for n in 0..400 {
            let points = (0..256).map(|x| Point::new(x as f32, n as f32)).collect();
            doc.add_annotation(Annotation::Pen { points, style });
        }
        for _ in 0..400 {
            doc.undo();
        }
        for _ in 0..400 {
            doc.redo();
        }
        assert_eq!(black_box(&doc).annotations().len(), 400);
        println!("{}", start.elapsed().as_micros());
        return;
    }
    let base = RgbaImage::from_fn(3840, 2160, |x, y| {
        Rgba([x as u8, y as u8, (x ^ y) as u8, 255])
    });
    let mut doc = Document::new(base);
    let rect = |x, y| Rect::from_points(Point::new(100.0, 100.0), Point::new(x, y));
    match mode.as_str() {
        "plain" => (),
        "crop" => doc.set_crop(Some(rect(740.0, 460.0))),
        "arrow" => doc.add_annotation(Annotation::Arrow {
            from: Point::new(100.0, 200.0),
            to: Point::new(900.0, 1000.0),
            head: ArrowHead::Tapered,
            style,
        }),
        "blur" => doc.add_annotation(Annotation::Blur {
            rect: rect(2020.0, 1180.0),
            sigma: 12.0,
        }),
        _ => panic!("unknown workload"),
    }
    let opts = RenderOptions { font_data: &[] };
    let start = Instant::now();
    let image = render_document(black_box(&doc), &opts);
    let elapsed = start.elapsed().as_micros();
    let mut sum = 0u64;
    for &byte in image.as_raw() {
        sum = sum.rotate_left(7).wrapping_add(byte as u64);
    }
    println!("{elapsed} {sum}");
}
