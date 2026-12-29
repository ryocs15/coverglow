//! Resizing and blurring with Pillow's fixed-point arithmetic (Resample.c, BoxBlur.c).

use super::image::Image;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub enum Filter {
    Box,
    Bilinear,
    Bicubic,
    Lanczos,
}

impl Filter {
    /// How far the filter reaches, in source pixels at 1:1.
    fn support(self) -> f64 {
        match self {
            Filter::Box => 0.5,
            Filter::Bilinear => 1.0,
            Filter::Bicubic => 2.0,
            Filter::Lanczos => 3.0,
        }
    }

    fn weight(self, x: f64) -> f64 {
        let sinc = |x: f64| if x == 0.0 { 1.0 } else { (x * PI).sin() / (x * PI) };
        const A: f64 = -0.5;
        match (self, x.abs()) {
            (Filter::Box, _) if x > -0.5 && x <= 0.5 => 1.0,
            (Filter::Bilinear, x) if x < 1.0 => 1.0 - x,
            (Filter::Bicubic, x) if x < 1.0 => ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0,
            (Filter::Bicubic, x) if x < 2.0 => (((x - 5.0) * x + 8.0) * x - 4.0) * A,
            (Filter::Lanczos, _) if (-3.0..3.0).contains(&x) => sinc(x) * sinc(x / 3.0),
            _ => 0.0,
        }
    }
}

const BITS: u32 = 32 - 8 - 2;

/// For each output pixel: the first source pixel and the weights from there on.
fn weights(from: usize, to: usize, filter: Filter) -> Vec<(usize, Vec<i32>)> {
    let scale = from as f64 / to as f64;
    let stretch = scale.max(1.0);
    let support = filter.support() * stretch;
    let inverse = 1.0 / stretch;
    (0..to)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            let first = (center - support + 0.5).max(0.0) as usize;
            let last = ((center + support + 0.5) as usize).min(from);
            let raw: Vec<f64> =
                (first..last).map(|x| filter.weight((x as f64 - center + 0.5) * inverse)).collect();
            let sum: f64 = raw.iter().sum();
            let fixed = |w: f64| {
                let w = if sum != 0.0 { w / sum } else { w } * (1 << BITS) as f64;
                (if w < 0.0 { w - 0.5 } else { w + 0.5 }) as i32
            };
            (first, raw.into_iter().map(fixed).collect())
        })
        .collect()
}

fn clip(sum: i32) -> u8 {
    (sum >> BITS).clamp(0, 255) as u8
}

fn horizontal<const N: usize>(src: &Image<N>, w: usize, filter: Filter) -> Image<N> {
    let weights = weights(src.w, w, filter);
    let mut out = Image::new(w, src.h, [0; N]);
    for (to, from) in out.data.chunks_mut(w * N).zip(src.data.chunks(src.w * N)) {
        for (to, (first, k)) in to.chunks_mut(N).zip(&weights) {
            let mut sums = [1 << (BITS - 1); N];
            for (p, k) in from[first * N..].chunks(N).zip(k) {
                for (sum, v) in sums.iter_mut().zip(p) {
                    *sum += *v as i32 * k;
                }
            }
            to.copy_from_slice(&sums.map(clip));
        }
    }
    out
}

fn vertical<const N: usize>(src: &Image<N>, h: usize, filter: Filter) -> Image<N> {
    let line = src.w * N;
    let mut out = Image::new(src.w, h, [0; N]);
    let mut sums = vec![0; line];
    for (to, (first, k)) in out.data.chunks_mut(line).zip(weights(src.h, h, filter)) {
        sums.fill(1 << (BITS - 1));
        for (from, k) in src.data[first * line..].chunks(line).zip(k) {
            for (sum, v) in sums.iter_mut().zip(from) {
                *sum += *v as i32 * k;
            }
        }
        for (to, sum) in to.iter_mut().zip(&sums) {
            *to = clip(*sum);
        }
    }
    out
}

/// Resize an image without transparency (Pillow premultiplies RGBA first, which this doesn't).
pub fn resize<const N: usize>(src: &Image<N>, w: usize, h: usize, filter: Filter) -> Image<N> {
    if src.w == 0 || src.h == 0 || w == 0 || h == 0 {
        return Image::new(w, h, [0; N]);
    }
    let (across, down) = (w != src.w, h != src.h);
    // Pillow shrinks the height first when that saves the most work; rounding depends on the order
    let less = (src.w as i64 - w as i64, src.h as i64 - h as i64);
    let height_first = less.1 > 0 && less.1 > less.0 * 2;
    match (across, down) {
        (false, false) => src.clone(),
        (true, false) => horizontal(src, w, filter),
        (false, true) => vertical(src, h, filter),
        _ if height_first => horizontal(&vertical(src, h, filter), w, filter),
        _ => vertical(&horizontal(src, w, filter), h, filter),
    }
}

/// Gaussian blur as three box blurs in each direction.
pub fn gaussian_blur<const N: usize>(src: &Image<N>, sigma: f32) -> Image<N> {
    const PASSES: usize = 3;
    // box radius, with a fraction, for this sigma: mia.uni-saarland.de/Publications/gwosdek-ssvm11.pdf
    let sigma2 = sigma * sigma / PASSES as f32;
    let length = (12.0 * sigma2 as f64 + 1.0).sqrt() as f32;
    let whole = ((length as f64 - 1.0) / 2.0).floor() as f32;
    let part = (2.0 * whole + 1.0) * (whole * (whole + 1.0) - 3.0 * sigma2)
        / (6.0 * (sigma2 - (whole + 1.0) * (whole + 1.0)));
    let radius = whole + part;
    if src.data.is_empty() || radius <= 0.0 {
        return src.clone();
    }
    let mut img = src.clone();
    for _ in 0..2 {
        for _ in 0..PASSES {
            box_blur_rows(&mut img, radius);
        }
        img = transpose(&img); // the second round blurs the columns and turns the image back
    }
    img
}

fn box_blur_rows<const N: usize>(img: &mut Image<N>, radius: f32) {
    let whole = radius as usize;
    let weight = ((1 << 24) as f32 / (radius * 2.0 + 1.0)) as u32;
    let edge = (1u32 << 24).saturating_sub((whole as u32 * 2 + 1) * weight) / 2; // the pixels partly covered
    let last = img.w - 1;
    let mut line = vec![0; img.w * N];
    for row in img.data.chunks_mut(img.w * N) {
        line.copy_from_slice(row);
        for band in 0..N {
            let at = |x: usize| line[x.min(last) * N + band] as u32;
            // the window left of the first pixel; beyond the edge the first / last pixel repeats
            let mut sum = at(0) * (whole as u32 + 1) + (0..whole).map(at).sum::<u32>();
            for x in 0..=last {
                let left = at((x).saturating_sub(whole + 1));
                sum = sum + at(x + whole) - left;
                let v = sum * weight + (left + at(x + whole + 1)) * edge;
                row[x * N + band] = ((v + (1 << 23)) >> 24) as u8;
            }
        }
    }
}

fn transpose<const N: usize>(img: &Image<N>) -> Image<N> {
    let mut out = Image::new(img.h, img.w, [0; N]);
    for (i, p) in img.data.chunks(N).enumerate() {
        let at = (i % img.w * img.h + i / img.w) * N;
        out.data[at..at + N].copy_from_slice(p);
    }
    out
}
