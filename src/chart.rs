// RGB plot in a Slint image. All titles, scales, values and gestures remain Slint items.
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
const W: usize = 204;
const H: usize = 81;
pub fn plot(samples: &[(u64, u64)], span: usize, max: u64, bars: bool) -> Image {
    let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(W as u32, H as u32);
    let px = buf.make_mut_slice();
    for (i, p) in px.iter_mut().enumerate() {
        *p = if (i / W) % 40 == 0 {
            [46, 58, 78]
        } else {
            [23, 33, 51]
        }
        .into();
    }
    let span = span.max(samples.len()).max(2);
    let skip = span - samples.len();
    let scaled = |v: u64| 80.0 - (v as f64 * 79.0 / max.max(1) as f64).min(79.);
    if bars {
        for (i, &(a, b)) in samples.iter().enumerate() {
            let start = (i + skip) * W / span;
            let end = ((i + skip + 1) * W / span)
                .saturating_sub(1)
                .max(start + 1)
                .min(W);
            for y in scaled(a.saturating_add(b)).round() as usize..80 {
                for x in start..end {
                    px[y * W + x] = if y >= scaled(a).round() as usize {
                        [47, 140, 255]
                    } else {
                        [52, 199, 89]
                    }
                    .into();
                }
            }
        }
    } else {
        for series in 0..2 {
            let mut prev = None;
            for x in 0..W {
                let pos = x as f64 * (span - 1) as f64 / (W - 1) as f64 - skip as f64;
                if pos < 0. || samples.is_empty() {
                    continue;
                }
                let get = |i: usize| {
                    let p = samples[i.min(samples.len() - 1)];
                    scaled(if series == 0 { p.0 } else { p.1 })
                };
                let y =
                    get(pos as usize) * (1. - pos.fract()) + get(pos as usize + 1) * pos.fract();
                let last = prev.unwrap_or(y);
                if series == 0 {
                    for row in y.ceil() as usize..80 {
                        px[row * W + x] = [31, 61, 101].into();
                    }
                }
                let tint = if series == 0 {
                    [47u8, 140, 255]
                } else {
                    [52, 199, 89]
                };
                for row in
                    (y.min(last) - 1.).max(0.) as usize..=(y.max(last) + 1.5).min(80.) as usize
                {
                    let dist = (row as f64 - y.max(last))
                        .max(y.min(last) - row as f64)
                        .max(0.);
                    let f = (1.42 - dist).clamp(0., 1.);
                    let p = &mut px[row * W + x];
                    let mix = |a: u8, b: u8| (a as f64 * (1. - f) + b as f64 * f).round() as u8;
                    *p = [mix(p.r, tint[0]), mix(p.g, tint[1]), mix(p.b, tint[2])].into();
                }
                prev = Some(y);
            }
        }
    }
    Image::from_rgb8(buf)
}
