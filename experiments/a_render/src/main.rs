//! Experiment A: the same scene of independently addressable vector entities
//! rendered by three candidates. One process per configuration so peak RSS is clean.
//!
//!   exp_a_render <vello|vello_cpu|tiny_skia> <entities> <fit|zoom> [cull] [out.png]
//!
//! Entities come in fours, echoing the visual reference: a name-tag outline
//! (stroked rounded rect), its label (glyph outlines), a cursor arrow (stroked
//! polygon) and a trail (wide cubic stroke with a gradient fading to transparent).
use std::time::Instant;
use vello::kurbo::{Affine, BezPath, CubicBez, PathEl, Point, Rect, RoundedRect, Shape, Stroke};
use vello::peniko::color::{AlphaColor, Srgb};
use vello::peniko::{Color, Fill, Gradient};

const W: u32 = 1920;
const H: u32 = 1200;
const FRAMES: usize = 24;
const WARMUP: usize = 4;
const CELL: (f64, f64) = (230.0, 70.0);

struct Ent {
    path: BezPath,
    pos: (f64, f64),
    color: [u8; 3],
    stroke: Option<f64>,
    fade: Option<(Point, Point)>,
    bbox: Rect,
}

struct Pen<'a>(&'a mut BezPath, f64, f64);
impl skrifa::outline::OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) { self.0.move_to((self.1 + x as f64, self.2 - y as f64)); }
    fn line_to(&mut self, x: f32, y: f32) { self.0.line_to((self.1 + x as f64, self.2 - y as f64)); }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to((self.1 + a as f64, self.2 - b as f64), (self.1 + x as f64, self.2 - y as f64));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.curve_to((self.1 + a as f64, self.2 - b as f64), (self.1 + c as f64, self.2 - d as f64), (self.1 + x as f64, self.2 - y as f64));
    }
    fn close(&mut self) { self.0.close_path(); }
}

fn label_path(font: &skrifa::FontRef, text: &str, size: f32) -> BezPath {
    use skrifa::MetadataProvider;
    let cmap = font.charmap();
    let outlines = font.outline_glyphs();
    let metrics = font.glyph_metrics(skrifa::instance::Size::new(size), skrifa::instance::LocationRef::default());
    let mut path = BezPath::new();
    let mut x = 0.0;
    for ch in text.chars() {
        let Some(gid) = cmap.map(ch) else { continue };
        if let Some(g) = outlines.get(gid) {
            let settings = skrifa::outline::DrawSettings::unhinted(skrifa::instance::Size::new(size), skrifa::instance::LocationRef::default());
            let _ = g.draw(settings, &mut Pen(&mut path, x, size as f64));
        }
        x += metrics.advance_width(gid).unwrap_or(size * 0.6) as f64;
    }
    path
}

fn scene(n: usize) -> (Vec<Ent>, Rect) {
    let data = std::fs::read("/System/Library/Fonts/Menlo.ttc").expect("Menlo");
    let font = skrifa::FontRef::from_index(&data, 0).expect("font");
    let names = ["Lucas Silva", "Olivia Tremblay", "Marcus Johnson", "Chinedu Okafor", "Lea Dubois", "Wei Zhang", "Emir Yilmaz", "you"];
    let hues: [[u8; 3]; 8] = [[52, 201, 150], [236, 112, 180], [160, 132, 250], [64, 214, 208], [72, 132, 246], [244, 208, 63], [244, 140, 60], [244, 120, 50]];
    let labels: Vec<(BezPath, f64)> = names.iter().map(|s| (label_path(&font, s, 15.0), s.chars().count() as f64 * 9.03 + 18.0)).collect();
    let groups = n / 4;
    let cols = ((groups as f64 * CELL.1 / CELL.0 * (W as f64 / H as f64)).sqrt().ceil() as usize).max(1);
    let mut ents = Vec::with_capacity(n);
    for g in 0..groups {
        let (cx, cy) = ((g % cols) as f64 * CELL.0, (g / cols) as f64 * CELL.1);
        let k = (g * 7 + g / cols) % 8;
        let (label, tag_w) = &labels[k];
        let wob = ((g * 37) % 23) as f64;
        let mut push = |path: BezPath, pos: (f64, f64), stroke, fade| {
            let b = path.bounding_box().inflate(3.0, 3.0) + vello::kurbo::Vec2::new(pos.0, pos.1);
            ents.push(Ent { path, pos, color: hues[k], stroke, fade, bbox: b });
        };
        // trail: cubic, wide stroke, fades out
        let (a, d) = (Point::new(150.0 + wob, 6.0), Point::new(12.0, 18.0));
        let trail = CubicBez::new(a, Point::new(90.0, -10.0 + wob), Point::new(40.0 + wob, 44.0), d).to_path(0.1);
        push(trail, (cx, cy), Some(4.0), Some((d, a)));
        // cursor arrow
        let mut arrow = BezPath::new();
        arrow.move_to((0.0, 0.0)); arrow.line_to((22.0, 9.0)); arrow.line_to((9.0, 13.0)); arrow.line_to((5.0, 25.0)); arrow.close_path();
        push(arrow, (cx + 4.0, cy + 10.0), Some(1.6), None);
        // tag outline and label
        push(RoundedRect::new(0.0, 0.0, *tag_w, 24.0, 1.5).to_path(0.1), (cx + 30.0, cy + 26.0), Some(1.5), None);
        push(label.clone(), (cx + 39.0, cy + 29.0), None, None);
    }
    let rows = groups.div_ceil(cols);
    (ents, Rect::new(0.0, -10.0, cols as f64 * CELL.0, rows as f64 * CELL.1))
}

fn rgba(c: [u8; 3], a: u8) -> Color { AlphaColor::<Srgb>::from_rgba8(c[0], c[1], c[2], a) }

fn usage() -> (f64, f64) {
    unsafe {
        let mut u: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut u);
        let cpu = u.ru_utime.tv_sec as f64 + u.ru_utime.tv_usec as f64 / 1e6 + u.ru_stime.tv_sec as f64 + u.ru_stime.tv_usec as f64 / 1e6;
        (cpu, u.ru_maxrss as f64 / 1048576.0)
    }
}

trait Backend {
    fn begin(&mut self);
    fn draw(&mut self, e: &Ent, t: Affine);
    /// Rasterize and block until pixels exist.
    fn finish(&mut self);
    fn png(&mut self, path: &str);
}

// ---------- GPU: Vello ----------
struct VelloB { cx: vello::util::RenderContext, id: usize, r: vello::Renderer, scene: vello::Scene, tex: vello::wgpu::Texture, view: vello::wgpu::TextureView }
impl VelloB {
    fn new() -> Self {
        use vello::wgpu;
        let mut cx = vello::util::RenderContext::new();
        let id = pollster::block_on(cx.device(None)).expect("no GPU device");
        let dev = &cx.devices[id].device;
        let r = vello::Renderer::new(dev, vello::RendererOptions { antialiasing_support: vello::AaSupport::area_only(), ..Default::default() }).expect("renderer");
        let tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: None, size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        Self { cx, id, r, scene: vello::Scene::new(), tex, view }
    }
    fn wait(&self) {
        use vello::wgpu;
        let d = &self.cx.devices[self.id];
        let (tx, rx) = std::sync::mpsc::channel();
        d.queue.on_submitted_work_done(move || { let _ = tx.send(()); });
        d.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let _ = rx.recv();
    }
}
impl Backend for VelloB {
    fn begin(&mut self) { self.scene.reset(); }
    fn draw(&mut self, e: &Ent, t: Affine) {
        let t = t * Affine::translate(e.pos);
        match (e.stroke, e.fade) {
            (Some(w), Some((p0, p1))) => {
                let g = Gradient::new_linear(p0, p1).with_stops([rgba(e.color, 255), rgba(e.color, 0)]);
                self.scene.stroke(&Stroke::new(w), t, &g, None, &e.path);
            }
            (Some(w), None) => self.scene.stroke(&Stroke::new(w), t, rgba(e.color, 255), None, &e.path),
            _ => self.scene.fill(Fill::NonZero, t, rgba(e.color, 255), None, &e.path),
        }
    }
    fn finish(&mut self) {
        let d = &self.cx.devices[self.id];
        let p = vello::RenderParams { base_color: AlphaColor::<Srgb>::from_rgba8(10, 10, 10, 255), width: W, height: H, antialiasing_method: vello::AaConfig::Area };
        self.r.render_to_texture(&d.device, &d.queue, &self.scene, &self.view, &p).expect("render");
        self.wait();
    }
    fn png(&mut self, path: &str) {
        use vello::wgpu;
        let d = &self.cx.devices[self.id];
        let buf = d.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (W * H * 4) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = d.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(self.tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None } }, wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 });
        d.queue.submit([enc.finish()]);
        buf.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
        d.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let data = buf.get_mapped_range(..).expect("range");
        write_png(path, &data);
    }
}

// ---------- CPU: vello_cpu ----------
struct CpuB { ctx: vello_cpu::RenderContext, res: vello_cpu::Resources, pix: vello_cpu::Pixmap }
impl CpuB {
    fn new() -> Self {
        Self { ctx: vello_cpu::RenderContext::new(W as u16, H as u16), res: vello_cpu::Resources::new(), pix: vello_cpu::Pixmap::new(W as u16, H as u16) }
    }
}
impl Backend for CpuB {
    fn begin(&mut self) {
        self.ctx.reset();
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.set_paint(AlphaColor::<Srgb>::from_rgba8(10, 10, 10, 255));
        self.ctx.fill_rect(&Rect::new(0.0, 0.0, W as f64, H as f64));
    }
    fn draw(&mut self, e: &Ent, t: Affine) {
        self.ctx.set_transform(t * Affine::translate(e.pos));
        match (e.stroke, e.fade) {
            (Some(w), Some((p0, p1))) => {
                self.ctx.set_paint(Gradient::new_linear(p0, p1).with_stops([rgba(e.color, 255), rgba(e.color, 0)]));
                self.ctx.set_stroke(Stroke::new(w));
                self.ctx.stroke_path(&e.path);
            }
            (Some(w), None) => { self.ctx.set_paint(rgba(e.color, 255)); self.ctx.set_stroke(Stroke::new(w)); self.ctx.stroke_path(&e.path); }
            _ => { self.ctx.set_paint(rgba(e.color, 255)); self.ctx.fill_path(&e.path); }
        }
    }
    fn finish(&mut self) { self.ctx.flush(); self.ctx.render(&mut self.pix, &mut self.res); }
    fn png(&mut self, path: &str) {
        let p = std::mem::replace(&mut self.pix, vello_cpu::Pixmap::new(1, 1));
        std::fs::write(path, p.into_png().expect("png")).unwrap();
    }
}

// ---------- CPU: tiny-skia ----------
struct SkiaB { pix: tiny_skia::Pixmap }
fn sk_path(p: &BezPath) -> Option<tiny_skia::Path> {
    let mut b = tiny_skia::PathBuilder::new();
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(a) => b.move_to(a.x as f32, a.y as f32),
            PathEl::LineTo(a) => b.line_to(a.x as f32, a.y as f32),
            PathEl::QuadTo(a, c) => b.quad_to(a.x as f32, a.y as f32, c.x as f32, c.y as f32),
            PathEl::CurveTo(a, c, d) => b.cubic_to(a.x as f32, a.y as f32, c.x as f32, c.y as f32, d.x as f32, d.y as f32),
            PathEl::ClosePath => b.close(),
        }
    }
    b.finish()
}
impl Backend for SkiaB {
    fn begin(&mut self) { self.pix.fill(tiny_skia::Color::from_rgba8(10, 10, 10, 255)); }
    fn draw(&mut self, e: &Ent, t: Affine) {
        let c = (t * Affine::translate(e.pos)).as_coeffs();
        let tr = tiny_skia::Transform::from_row(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32, c[4] as f32, c[5] as f32);
        let Some(path) = sk_path(&e.path) else { return };
        let mut paint = tiny_skia::Paint::default();
        paint.anti_alias = true;
        let col = |a| tiny_skia::Color::from_rgba8(e.color[0], e.color[1], e.color[2], a);
        match (e.stroke, e.fade) {
            (Some(w), Some((p0, p1))) => {
                paint.shader = tiny_skia::LinearGradient::new(
                    tiny_skia::Point::from_xy(p0.x as f32, p0.y as f32), tiny_skia::Point::from_xy(p1.x as f32, p1.y as f32),
                    vec![tiny_skia::GradientStop::new(0.0, col(255)), tiny_skia::GradientStop::new(1.0, col(0))],
                    tiny_skia::SpreadMode::Pad, tiny_skia::Transform::identity()).expect("gradient");
                self.pix.stroke_path(&path, &paint, &tiny_skia::Stroke { width: w as f32, ..Default::default() }, tr, None);
            }
            (Some(w), None) => { paint.set_color(col(255)); self.pix.stroke_path(&path, &paint, &tiny_skia::Stroke { width: w as f32, ..Default::default() }, tr, None); }
            _ => { paint.set_color(col(255)); self.pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, tr, None); }
        }
    }
    fn finish(&mut self) {}
    fn png(&mut self, path: &str) { self.pix.save_png(path).unwrap(); }
}

fn write_png(path: &str, rgba: &[u8]) {
    let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut e = png::Encoder::new(f, W, H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (backend, n, view) = (a[1].as_str(), a[2].parse::<usize>().unwrap(), a[3].as_str());
    let cull = a.iter().any(|s| s == "cull");
    let out = a.iter().find(|s| s.ends_with(".png")).cloned();

    let t0 = Instant::now();
    let (ents, world) = scene(n);
    let build_ms = t0.elapsed().as_secs_f64() * 1e3;

    let t0 = Instant::now();
    let mut b: Box<dyn Backend> = match backend {
        "vello" => Box::new(VelloB::new()),
        "vello_cpu" => Box::new(CpuB::new()),
        "tiny_skia" => Box::new(SkiaB { pix: tiny_skia::Pixmap::new(W, H).unwrap() }),
        _ => panic!("backend"),
    };
    let init_ms = t0.elapsed().as_secs_f64() * 1e3;

    let fit = (W as f64 / world.width()).min(H as f64 / world.height());
    let scale = if view == "fit" { fit } else { 2.0 };
    let (mut enc, mut ras, mut drawn) = (vec![], vec![], 0usize);
    let (cpu0, _) = usage();
    let wall0 = Instant::now();
    for f in 0..FRAMES {
        // a small pan every frame, as during a drag
        let pan = f as f64 * 3.0;
        let t = Affine::translate((-pan * scale, -pan * scale * 0.5)) * Affine::scale(scale);
        let visible = t.inverse().transform_rect_bbox(Rect::new(0.0, 0.0, W as f64, H as f64));
        let t1 = Instant::now();
        b.begin();
        drawn = 0;
        for e in &ents {
            if cull && e.bbox.intersect(visible).is_zero_area() && !visible.contains(e.bbox.center()) { continue; }
            b.draw(e, t);
            drawn += 1;
        }
        let t2 = Instant::now();
        b.finish();
        let t3 = Instant::now();
        if f >= WARMUP { enc.push((t2 - t1).as_secs_f64() * 1e3); ras.push((t3 - t2).as_secs_f64() * 1e3); }
    }
    let wall = wall0.elapsed().as_secs_f64();
    let (cpu1, rss) = usage();
    if let Some(p) = out { b.png(&p); }
    let med = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] };
    let p95 = |v: &Vec<f64>| v[(v.len() as f64 * 0.95) as usize - 1];
    let (e, r) = (med(&mut enc), med(&mut ras));
    println!("{{\"backend\":\"{backend}\",\"entities\":{},\"view\":\"{view}\",\"cull\":{cull},\"drawn\":{drawn},\"scene_build_ms\":{build_ms:.1},\"init_ms\":{init_ms:.0},\"encode_ms\":{e:.2},\"raster_ms\":{r:.2},\"frame_ms\":{:.2},\"raster_p95_ms\":{:.2},\"cpu_s_per_frame\":{:.4},\"cores_used\":{:.2},\"peak_rss_mib\":{rss:.0}}}",
        ents.len(), e + r, p95(&ras), (cpu1 - cpu0) / FRAMES as f64, (cpu1 - cpu0) / wall);
}
