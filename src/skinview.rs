//! Software 3D Minecraft player preview drawn with egui meshes (orthographic, painter's algorithm),
//! plus a small rounded-gradient helper used by the skin cards.
use eframe::egui::{
    epaint::{Mesh, Vertex, WHITE_UV},
    pos2, Color32, ColorImage, Context, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions,
};
use image::{ImageFormat, RgbaImage};

type V = [f32; 3];

#[derive(Clone)]
pub struct SkinTex {
    /// Skin with alpha forced to 255 (base layer is always opaque in game).
    pub base: TextureHandle,
    /// Original skin (overlay layers keep their transparency).
    pub over: TextureHandle,
}

fn decode(png: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory_with_format(png, ImageFormat::Png)
        .map(|i| i.to_rgba8())
        .map_err(|e| format!("Invalid PNG: {e}"))
}

/// Mirrors the legacy 64x32 right limbs onto the left limbs, giving a 64x64 skin.
fn upgrade_legacy(img: &RgbaImage) -> RgbaImage {
    let w = img.width();
    let s = w / 64;
    let mut out = RgbaImage::new(w, w);
    image::imageops::replace(&mut out, img, 0, 0);
    // (x, y, w, h) of each face inside a 16x16 limb region, in 1/64 units
    let faces: [(u32, u32, u32, u32); 6] = [(4, 0, 4, 4), (8, 0, 4, 4), (0, 4, 4, 12), (4, 4, 4, 12), (8, 4, 4, 12), (12, 4, 4, 12)];
    for (sx, sy, dx, dy) in [(0u32, 16u32, 16u32, 48u32), (40, 16, 32, 48)] {
        for (fx, fy, fw, fh) in faces {
            let dest_fx = if fy == 4 {
                match fx {
                    0 => 8,
                    8 => 0,
                    v => v,
                }
            } else {
                fx
            };
            for y in 0..fh * s {
                for x in 0..fw * s {
                    let px = *img.get_pixel((sx + fx) * s + x, (sy + fy) * s + y);
                    out.put_pixel((dx + dest_fx) * s + (fw * s - 1 - x), (dy + fy) * s + y, px);
                }
            }
        }
    }
    out
}

pub fn load_skin(ctx: &Context, name: &str, png: &[u8]) -> Result<SkinTex, String> {
    let img = decode(png)?;
    let (w, h) = img.dimensions();
    if w < 64 || w % 64 != 0 || !(h == w || h * 2 == w) {
        return Err(format!("Skin must be 64x64 or 64x32 (or an HD multiple), got {w}x{h}"));
    }
    let img = if h * 2 == w { upgrade_legacy(&img) } else { img };
    let size = [w as usize, w as usize];
    let over = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let mut opaque = img.clone();
    for p in opaque.pixels_mut() {
        p.0[3] = 255;
    }
    let base = ColorImage::from_rgba_unmultiplied(size, opaque.as_raw());
    Ok(SkinTex {
        base: ctx.load_texture(format!("skin-base-{name}"), base, TextureOptions::NEAREST),
        over: ctx.load_texture(format!("skin-over-{name}"), over, TextureOptions::NEAREST),
    })
}

pub fn load_cape(ctx: &Context, name: &str, png: &[u8]) -> Result<TextureHandle, String> {
    let img = decode(png)?;
    let size = [img.width() as usize, img.height() as usize];
    Ok(ctx.load_texture(format!("cape-{name}"), ColorImage::from_rgba_unmultiplied(size, img.as_raw()), TextureOptions::NEAREST))
}

// ---------- model ----------

struct Face {
    p: [V; 4],
    uv: [[f32; 2]; 4],
    n: V,
    /// 0 = base skin, 1 = overlay skin, 2 = cape
    layer: u8,
}

#[derive(Clone, Copy)]
struct Xf {
    /// rotate 180 degrees around Y (cape outer side faces the back)
    flip: bool,
    /// rotation around X axis (radians) around `pivot`
    tilt: f32,
    pivot: V,
}

const NO_XF: Xf = Xf { flip: false, tilt: 0.0, pivot: [0.0; 3] };

fn tilt(p: V, pivot: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    let y = p[1] - pivot[1];
    let z = p[2] - pivot[2];
    [p[0], pivot[1] + y * c - z * s, pivot[2] + z * c + y * s]
}

#[allow(clippy::too_many_arguments)]
fn cuboid(out: &mut Vec<Face>, layer: u8, uv0: (f32, f32), size: (f32, f32, f32), c: V, infl: f32, grid: (f32, f32), xf: Xf) {
    let (w, h, d) = size;
    let (u, v) = uv0;
    let (hx, hy, hz) = (w / 2.0 + infl, h / 2.0 + infl, d / 2.0 + infl);
    let faces: [([V; 4], V, (f32, f32, f32, f32)); 6] = [
        ([[-hx, hy, hz], [hx, hy, hz], [hx, -hy, hz], [-hx, -hy, hz]], [0.0, 0.0, 1.0], (u + d, v + d, w, h)),
        ([[hx, hy, -hz], [-hx, hy, -hz], [-hx, -hy, -hz], [hx, -hy, -hz]], [0.0, 0.0, -1.0], (u + 2.0 * d + w, v + d, w, h)),
        ([[-hx, hy, -hz], [-hx, hy, hz], [-hx, -hy, hz], [-hx, -hy, -hz]], [-1.0, 0.0, 0.0], (u, v + d, d, h)),
        ([[hx, hy, hz], [hx, hy, -hz], [hx, -hy, -hz], [hx, -hy, hz]], [1.0, 0.0, 0.0], (u + d + w, v + d, d, h)),
        ([[-hx, hy, -hz], [hx, hy, -hz], [hx, hy, hz], [-hx, hy, hz]], [0.0, 1.0, 0.0], (u + d, v, w, d)),
        ([[-hx, -hy, hz], [hx, -hy, hz], [hx, -hy, -hz], [-hx, -hy, -hz]], [0.0, -1.0, 0.0], (u + d + w, v, w, d)),
    ];
    let e = 0.02;
    for (pts, n, (x0, y0, ww, hh)) in faces {
        let (a, b, cc, dd) = ((x0 + e) / grid.0, (y0 + e) / grid.1, (x0 + ww - e) / grid.0, (y0 + hh - e) / grid.1);
        let place = |q: V| -> V {
            let q = if xf.flip { [-q[0], q[1], -q[2]] } else { q };
            let q = [q[0] + c[0], q[1] + c[1], q[2] + c[2]];
            if xf.tilt != 0.0 { tilt(q, xf.pivot, xf.tilt) } else { q }
        };
        let mut nn = if xf.flip { [-n[0], n[1], -n[2]] } else { n };
        if xf.tilt != 0.0 {
            nn = tilt(nn, [0.0; 3], xf.tilt);
        }
        out.push(Face { p: pts.map(place), uv: [[a, b], [cc, b], [cc, dd], [a, dd]], n: nn, layer });
    }
}

fn player(slim: bool, with_cape: bool) -> Vec<Face> {
    let g = (64.0, 64.0);
    let aw = if slim { 3.0 } else { 4.0 };
    let ax = 4.0 + aw / 2.0;
    let mut f = Vec::with_capacity(84);
    let parts: [((f32, f32), (f32, f32, f32), V, f32, u8); 12] = [
        ((0.0, 0.0), (8.0, 8.0, 8.0), [0.0, 28.0, 0.0], 0.0, 0),
        ((16.0, 16.0), (8.0, 12.0, 4.0), [0.0, 18.0, 0.0], 0.0, 0),
        ((40.0, 16.0), (aw, 12.0, 4.0), [-ax, 18.0, 0.0], 0.0, 0),
        ((32.0, 48.0), (aw, 12.0, 4.0), [ax, 18.0, 0.0], 0.0, 0),
        ((0.0, 16.0), (4.0, 12.0, 4.0), [-2.0, 6.0, 0.0], 0.0, 0),
        ((16.0, 48.0), (4.0, 12.0, 4.0), [2.0, 6.0, 0.0], 0.0, 0),
        ((32.0, 0.0), (8.0, 8.0, 8.0), [0.0, 28.0, 0.0], 0.5, 1),
        ((16.0, 32.0), (8.0, 12.0, 4.0), [0.0, 18.0, 0.0], 0.25, 1),
        ((40.0, 32.0), (aw, 12.0, 4.0), [-ax, 18.0, 0.0], 0.25, 1),
        ((48.0, 48.0), (aw, 12.0, 4.0), [ax, 18.0, 0.0], 0.25, 1),
        ((0.0, 32.0), (4.0, 12.0, 4.0), [-2.0, 6.0, 0.0], 0.25, 1),
        ((0.0, 48.0), (4.0, 12.0, 4.0), [2.0, 6.0, 0.0], 0.25, 1),
    ];
    for (uv, size, c, infl, layer) in parts {
        cuboid(&mut f, layer, uv, size, c, infl, g, NO_XF);
    }
    if with_cape {
        let xf = Xf { flip: true, tilt: 0.12, pivot: [0.0, 24.0, -2.0] };
        cuboid(&mut f, 2, (0.0, 0.0), (10.0, 16.0, 1.0), [0.0, 16.0, -2.55], 0.0, (64.0, 32.0), xf);
    }
    f
}

/// Draws the player inside `rect`. `yaw` rotates around the vertical axis, `pitch` tilts the camera down.
pub fn draw_player(p: &Painter, rect: Rect, yaw: f32, pitch: f32, slim: bool, skin: &SkinTex, cape: Option<&TextureHandle>) {
    let faces = player(slim, cape.is_some());
    let scale = rect.height() / 38.0;
    let c = rect.center();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let cam = |q: V, pt: bool| -> V {
        let q = if pt { [q[0], q[1] - 16.0, q[2]] } else { q };
        let x = q[0] * cy + q[2] * sy;
        let z = -q[0] * sy + q[2] * cy;
        [x, q[1] * cp - z * sp, q[1] * sp + z * cp]
    };
    let light = [0.35f32, 0.55, 0.76];
    let mut list: Vec<(f32, Mesh)> = Vec::with_capacity(faces.len());
    for f in &faces {
        let n = cam(f.n, false);
        if n[2] <= 0.0 {
            continue;
        }
        let id = match f.layer {
            0 => skin.base.id(),
            1 => skin.over.id(),
            _ => match cape {
                Some(t) => t.id(),
                None => continue,
            },
        };
        let pts = f.p.map(|q| cam(q, true));
        let depth = pts.iter().map(|q| q[2]).sum::<f32>() / 4.0;
        let shade = 0.62 + 0.38 * (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0);
        let g = (255.0 * shade.min(1.0)) as u8;
        let color = Color32::from_rgb(g, g, g);
        let mut m = Mesh::with_texture(id);
        for i in 0..4 {
            m.vertices.push(Vertex { pos: pos2(c.x + pts[i][0] * scale, c.y - pts[i][1] * scale), uv: pos2(f.uv[i][0], f.uv[i][1]), color });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        list.push((depth, m));
    }
    list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, m) in list {
        p.add(Shape::mesh(m));
    }
}

/// Draws only the head (base + hat layer) centered in `rect`; `dim` 0..1 darkens it.
pub fn draw_head(p: &Painter, rect: Rect, yaw: f32, pitch: f32, skin: &SkinTex, dim: f32) {
    let grid = (64.0, 64.0);
    let mut faces = Vec::with_capacity(12);
    cuboid(&mut faces, 0, (0.0, 0.0), (8.0, 8.0, 8.0), [0.0; 3], 0.0, grid, NO_XF);
    cuboid(&mut faces, 1, (32.0, 0.0), (8.0, 8.0, 8.0), [0.0; 3], 0.5, grid, NO_XF);
    let scale = rect.height() / 12.5;
    let c = rect.center();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let cam = |q: V| -> V {
        let x = q[0] * cy + q[2] * sy;
        let z = -q[0] * sy + q[2] * cy;
        [x, q[1] * cp - z * sp, q[1] * sp + z * cp]
    };
    let light = [0.35f32, 0.55, 0.76];
    let k = 1.0 - 0.7 * dim.clamp(0.0, 1.0);
    let mut list: Vec<(f32, Mesh)> = Vec::with_capacity(faces.len());
    for f in &faces {
        let n = cam(f.n);
        if n[2] <= 0.0 {
            continue;
        }
        let id = if f.layer == 0 { skin.base.id() } else { skin.over.id() };
        let pts = f.p.map(cam);
        let depth = pts.iter().map(|q| q[2]).sum::<f32>() / 4.0;
        let shade = 0.62 + 0.38 * (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0);
        let g = (255.0 * shade.min(1.0) * k) as u8;
        let mut m = Mesh::with_texture(id);
        for i in 0..4 {
            m.vertices.push(Vertex { pos: pos2(c.x + pts[i][0] * scale, c.y - pts[i][1] * scale), uv: pos2(f.uv[i][0], f.uv[i][1]), color: Color32::from_rgb(g, g, g) });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        list.push((depth, m));
    }
    list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, m) in list {
        p.add(Shape::mesh(m));
    }
}

// ---------- gradient ----------

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// Rounded rectangle filled with a diagonal gradient (`c0` top-left -> `c1` bottom-right).
pub fn gradient_rrect(p: &Painter, rect: Rect, radius: f32, c0: Color32, c1: Color32) {
    p.add(gradient_rrect_shape(rect, radius, c0, c1));
}

/// Same gradient as `gradient_rrect`, returned as a shape so it can be stored into a reserved painter slot.
pub fn gradient_rrect_shape(rect: Rect, radius: f32, c0: Color32, c1: Color32) -> Shape {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (rect.right() - r, rect.top() + r, -90.0f32),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (rect.left() + r, rect.bottom() - r, 90.0),
        (rect.left() + r, rect.top() + r, 180.0),
    ];
    let mut pts = Vec::with_capacity(32);
    for (cx, cy, start) in corners {
        for i in 0..=6 {
            let a = (start + i as f32 * 15.0).to_radians();
            pts.push(pos2(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    let color_at = |q: Pos2| mix(c0, c1, ((q.x - rect.left()) / rect.width() + (q.y - rect.top()) / rect.height()) / 2.0);
    let mut m = Mesh::default();
    m.vertices.push(Vertex { pos: rect.center(), uv: WHITE_UV, color: color_at(rect.center()) });
    for q in &pts {
        m.vertices.push(Vertex { pos: *q, uv: WHITE_UV, color: color_at(*q) });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    Shape::mesh(m)
}

/// Equal-width columns filling `avail`: returns (columns, card width).
pub fn grid_cols(avail: f32, min_w: f32, gap: f32) -> (usize, f32) {
    let avail = (avail - 1.0).max(min_w);
    let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
    (cols, (avail - gap * (cols as f32 - 1.0)) / cols as f32)
}
