//! The colour a cover stands for: reduced to 10 colours by median cut (Pillow's Quant.c), the most
//! striking one is picked.

use super::image::Rgb;
use super::scale::{Filter, resize};
use crate::palette::{Seed, rgb_to_hls};
use std::collections::BTreeMap;

type Color = [u8; 3];

/// A box of colours with how often each occurs, or the two boxes it was split into.
struct Node {
    colors: Vec<(Color, u32)>,
    pixels: u32,
    parts: Option<(usize, usize)>,
}

/// Boxes by size, biggest first. Written out because the order of equal ones decides the result.
struct Heap(Vec<(u32, usize)>);

impl Heap {
    fn push(&mut self, item: (u32, usize)) {
        self.0.push(item);
        let mut k = self.0.len();
        while k > 1 && item.0 > self.0[k / 2 - 1].0 {
            self.0[k - 1] = self.0[k / 2 - 1];
            k /= 2;
        }
        self.0[k - 1] = item;
    }

    fn pop(&mut self) -> Option<usize> {
        let top = *self.0.first()?;
        let last = self.0.pop()?;
        let n = self.0.len();
        if n > 0 {
            let mut k = 1;
            while k * 2 <= n {
                let mut l = k * 2;
                if l < n && self.0[l - 1].0 < self.0[l].0 {
                    l += 1;
                }
                if last.0 > self.0[l - 1].0 {
                    break;
                }
                self.0[k - 1] = self.0[l - 1];
                k = l;
            }
            self.0[k - 1] = last;
        }
        Some(top.1)
    }
}

/// Split a box at the middle of its pixels along its longest side (weighted by brightness).
fn split(node: &mut Node) -> [Node; 2] {
    let side = |axis: usize, weight: i32| {
        let values = || node.colors.iter().map(|(c, _)| c[axis] as i32);
        (values().max().unwrap_or(0) - values().min().unwrap_or(0)) * weight
    };
    let lengths = [side(0, 77), side(1, 150), side(2, 29)];
    let axis = (1..3).fold(0, |best, i| if lengths[i] > lengths[best] { i } else { best });
    let mut colors = std::mem::take(&mut node.colors);
    colors.sort_by_key(|(c, _)| std::cmp::Reverse(c[axis]));
    let mut sum = 0;
    let middle = colors.iter().position(|(_, n)| {
        sum += n;
        sum * 2 > node.pixels
    });
    // equal values stay together: on the left, or if that is everything, the darkest go right
    let at = colors[middle.unwrap_or(0)].0[axis];
    let mut cut = colors.partition_point(|(c, _)| c[axis] >= at);
    if cut == colors.len() {
        let last = colors[cut - 1].0[axis];
        cut = colors.partition_point(|(c, _)| c[axis] > last);
    }
    let right = colors.split_off(cut);
    [colors, right].map(|colors| Node { pixels: colors.iter().map(|c| c.1).sum(), colors, parts: None })
}

/// The boxes' colours in the order Pillow numbers them.
fn leaves(nodes: &[Node], at: usize, out: &mut Vec<usize>) {
    match nodes[at].parts {
        Some((l, r)) => {
            leaves(nodes, l, out);
            leaves(nodes, r, out);
        }
        None if !nodes[at].colors.is_empty() => out.push(at),
        None => {}
    }
}

fn distance(a: Color, b: Color) -> u32 {
    a.iter().zip(b).map(|(a, b)| (*a as i32 - b as i32).pow(2) as u32).sum()
}

/// At most n colours that stand for the pixels, each with the number of pixels nearest to it.
fn median_cut(pixels: &[Color], n: usize) -> Vec<(Color, u32)> {
    let mut counts: BTreeMap<Color, u32> = BTreeMap::new();
    for p in pixels {
        *counts.entry(*p).or_default() += 1;
    }
    let root = Node { colors: counts.into_iter().collect(), pixels: pixels.len() as u32, parts: None };
    let mut heap = Heap(vec![(root.pixels, 0)]);
    let mut nodes = vec![root];
    'split: for _ in 1..n {
        let biggest = loop {
            let Some(i) = heap.pop() else { break 'split };
            if nodes[i].colors.len() > 1 {
                break i;
            }
        };
        let parts = split(&mut nodes[biggest]);
        nodes[biggest].parts = Some((nodes.len(), nodes.len() + 1));
        for part in parts {
            heap.push((part.pixels, nodes.len()));
            nodes.push(part);
        }
    }

    let mut boxes = Vec::new();
    leaves(&nodes, 0, &mut boxes);
    let mean = |i: &usize| {
        let node = &nodes[*i];
        [0, 1, 2].map(|band| {
            let sum: u32 = node.colors.iter().map(|(c, n)| c[band] as u32 * n).sum();
            (0.5 + sum as f64 / node.pixels as f64) as u8
        })
    };
    let palette: Vec<Color> = boxes.iter().map(mean).collect();
    let mut out: Vec<(Color, u32)> = palette.iter().map(|c| (*c, 0)).collect();
    for (own, node) in boxes.iter().enumerate() {
        // the other colours, nearest to this box's colour first
        let mut near: Vec<(u32, usize)> =
            palette.iter().enumerate().map(|(i, c)| (distance(palette[own], *c), i)).collect();
        near.sort_unstable();
        for (color, count) in &nodes[*node].colors {
            let first = distance(palette[own], *color);
            let mut best = (first, own);
            for (_, i) in near.iter().take_while(|(d, _)| *d <= first * 4) {
                let d = distance(palette[*i], *color);
                if d < best.0 {
                    best = (d, *i);
                }
            }
            out[best.1].1 += count;
        }
    }
    out
}

/// Hue and saturation of the cover's most striking colour: common, colourful, neither very dark
/// nor very bright. (0, 0) for black and white covers.
pub fn seed_from_image(img: &Rgb) -> Seed {
    let small = resize(img, 48, 48, Filter::Bicubic);
    let pixels: Vec<Color> = small.data.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let mut best = ((0.0, 0.0), -1.0);
    for (color, count) in median_cut(&pixels, 10) {
        let (h, l, s) = rgb_to_hls(color.map(|v| v as f64 / 255.0));
        let score = count as f64 * (s + 0.05) * (1.15 - (l - 0.5).abs());
        if count > 0 && (0.06..=0.96).contains(&l) && score > best.1 {
            best = ((h, s), score);
        }
    }
    best.0
}
