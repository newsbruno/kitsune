//! Headless rasteriser: no window, no GPU. Used for the agent's `see` verb, tests and PNG export.
use crate::{Cmd, Paint, Painter, Pictures, Rgba};
use std::collections::HashMap;
use std::sync::Arc;
use vello_cpu::peniko::{ImageQuality, ImageSampler};
use vello_cpu::{Image, ImageSource, PixelMetadata};
use kurbo::{Affine, BezPath, Rect, Shape, Stroke};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::peniko::Gradient;
use vello_cpu::{Pixmap, RenderContext, Resources};

struct Cpu<'a>(&'a mut RenderContext, &'a Pictures, HashMap<String, Arc<Pixmap>>);

fn rgba(c: Rgba) -> AlphaColor<Srgb> {
    AlphaColor::<Srgb>::from_rgba8(c[0], c[1], c[2], c[3])
}
impl Cpu<'_> {
    fn set(&mut self, p: &Paint) {
        match p {
            Paint::Solid(c) => self.0.set_paint(rgba(*c)),
            Paint::Fade { from, to, color } => self.0.set_paint(Gradient::new_linear(*from, *to).with_stops([rgba(*color), rgba([color[0], color[1], color[2], 0])])),
            Paint::Linear { from, to, stops } => self.0.set_paint(Gradient::new_linear(*from, *to).with_stops(stops.iter().map(|c| rgba(*c)).collect::<Vec<_>>().as_slice())),
            Paint::Image(i) => self.0.set_paint(rgba(i.back)),
        }
    }
    /// A picture inside `path`; its stand-in colour when there are no pixels by that name.
    fn picture(&mut self, path: &BezPath, img: &crate::Img) -> bool {
        let Some(pic) = self.1.get(&img.name) else { return false };
        let pix = self.2.entry(img.name.clone()).or_insert_with(|| {
            Arc::new(Pixmap::from_parts((*pic.rgba).clone(), pic.w as u16, pic.h as u16, PixelMetadata::new(vello_cpu::peniko::ImageAlphaType::Alpha, true)))
        }).clone();
        let at = img.placement(pic.w, pic.h);
        self.0.push_clip_path(path);
        self.0.set_paint(Image { image: ImageSource::Pixmap(pix), sampler: ImageSampler::default().with_quality(ImageQuality::High).with_alpha(img.alpha as f32) });
        self.0.set_paint_transform(at);
        self.0.fill_path(&(at * Rect::new(0.0, 0.0, pic.w as f64, pic.h as f64).to_path(0.1)));
        self.0.set_paint_transform(Affine::IDENTITY);
        self.0.pop_clip();
        true
    }
}
impl Painter for Cpu<'_> {
    fn fill(&mut self, path: &BezPath, paint: &Paint) {
        if let Paint::Image(i) = paint {
            if self.picture(path, i) {
                return;
            }
        }
        self.set(paint);
        self.0.fill_path(path);
    }
    fn stroke(&mut self, path: &BezPath, paint: &Paint, width: f64) {
        self.set(paint);
        self.0.set_stroke(Stroke::new(width).with_caps(kurbo::Cap::Round).with_join(kurbo::Join::Round));
        self.0.stroke_path(path);
    }
    fn dashed(&mut self, path: &BezPath, paint: &Paint, width: f64, dash: f64) {
        self.set(paint);
        self.0.set_stroke(Stroke::new(width).with_caps(kurbo::Cap::Butt).with_dashes(0.0, [dash, dash]));
        self.0.stroke_path(path);
    }
    fn shadow(&mut self, rect: Rect, radius: f64, blur: f64, color: Rgba) {
        self.0.set_paint(rgba(color));
        self.0.fill_blurred_rounded_rect(&rect, radius as f32, (blur / 2.0) as f32);
    }
    fn push_clip(&mut self, path: &BezPath) {
        self.0.push_clip_path(path);
    }
    fn pop_clip(&mut self) {
        self.0.pop_clip();
    }
}

/// Renders `region` of the commands' coordinate space into a PNG `width` pixels wide.
pub fn png(cmds: &[Cmd], region: Rect, width: u16, background: Rgba) -> Vec<u8> {
    png_with(cmds, region, width, background, &Pictures::new())
}

/// As `png`, with the granted pictures that image entities name.
pub fn png_with(cmds: &[Cmd], region: Rect, width: u16, background: Rgba, pictures: &Pictures) -> Vec<u8> {
    let scale = width as f64 / region.width().max(1e-6);
    let height = (region.height() * scale).round().clamp(1.0, 8192.0) as u16;
    let mut ctx = RenderContext::new(width, height);
    ctx.set_paint(rgba(background));
    ctx.fill_rect(&Rect::new(0.0, 0.0, width as f64, height as f64));
    ctx.set_transform(Affine::scale(scale) * Affine::translate((-region.x0, -region.y0)));
    crate::paint(cmds, region, &mut Cpu(&mut ctx, pictures, HashMap::new()));
    ctx.flush();
    let mut pix = Pixmap::new(width, height);
    ctx.render(&mut pix, &mut Resources::new());
    pix.into_png().unwrap_or_default()
}
