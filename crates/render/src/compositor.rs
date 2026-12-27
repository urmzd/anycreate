//! Draws one frame: layers from bottom to top, each with its effects, mask and blend.

use crate::{
    effects::{Effects, MAX_PARAMS},
    gpu::{Gpu, Picture},
    letters::Letters,
    media::Media,
};
use anycreate_core::{Arrive, Blend, Effect, Film, Fit, GradientShape, Kind, Layer, Mask, MaskShape, Reveal, Text};
use bytemuck::{Pod, Zeroable};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    rc::Rc,
};

/// Layers mix in half floats, so a glow or a stack of effects does not band.
pub const WORK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Something that could not be drawn. The rest of the frame is still there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Problem {
    pub line: Option<u32>,
    pub file: Option<String>,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => write!(f, "{file} line {line}: {}", self.message),
            (None, Some(line)) => write!(f, "Line {line}: {}", self.message),
            _ => f.write_str(&self.message),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BoxData {
    film: [f32; 2],
    position: [f32; 2],
    anchor: [f32; 2],
    scale: [f32; 2],
    rect: [f32; 4],
    uv: [f32; 4],
    size: [f32; 2],
    turn: [f32; 2],
    kind: u32,
    mask: u32,
    invert: u32,
    stops: u32,
    opacity: f32,
    radius: f32,
    stroke: f32,
    pixel: f32,
    mask_place: [f32; 4],
    mask_edge: [f32; 2],
    center: [f32; 2],
    colors: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MixData {
    film: [f32; 2],
    opacity: f32,
    mode: u32,
    mask: u32,
    invert: u32,
    pixel: f32,
    pad: f32,
    place: [f32; 4],
    edge: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameData {
    film: [f32; 2],
    time: f32,
    local: f32,
    frame: f32,
    pass: f32,
    pixel: f32,
    pad: f32,
}

/// What one frame needs while it is drawn.
struct Job<'a> {
    film: &'a Film,
    frame: i64,
    seconds: f64,
    size: [u32; 2],
    /// One output pixel, in film pixels.
    pixel: f32,
    encoder: wgpu::CommandEncoder,
    problems: Vec<Problem>,
}

/// A mask for one frame, ready for a shader.
#[derive(Clone, Default)]
struct Cut {
    kind: u32,
    invert: u32,
    place: [f32; 4],
    edge: [f32; 2],
    matte: Option<Rc<Picture>>,
}

pub struct Compositor {
    pub gpu: Gpu,
    pub media: Media,
    letters: Letters,
    effects: Effects,
    samp: wgpu::Sampler,
    white: Picture,
    layer: wgpu::RenderPipeline,
    layer_layout: wgpu::BindGroupLayout,
    mix: wgpu::RenderPipeline,
    mix_layout: wgpu::BindGroupLayout,
    screen: wgpu::RenderPipeline,
    luma: wgpu::RenderPipeline,
    chroma: wgpu::RenderPipeline,
    output_layout: wgpu::BindGroupLayout,
    spare: Vec<Picture>,
}

/// `uniforms`, then a sampler, then `pictures`.
pub(crate) fn layout(gpu: &Gpu, uniforms: u32, pictures: u32) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
    let mut entries: Vec<_> = (0..uniforms)
        .map(|i| entry(i, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }))
        .collect();
    entries.push(entry(uniforms, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)));
    entries.extend((0..pictures).map(|i| {
        entry(
            uniforms + 1 + i,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        )
    }));
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries })
}

pub(crate) fn pipeline(
    gpu: &Gpu,
    module: &wgpu::ShaderModule,
    fragment: &str,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    strip: bool,
) -> wgpu::RenderPipeline {
    let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState {
            topology: if strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList },
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Compositor {
    pub fn new(gpu: Gpu) -> Self {
        let load = |label, code: &str| {
            gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(code.into()) })
        };
        let (layer_code, mix_code, output_code) = (
            load("layer", include_str!("shaders/layer.wgsl")),
            load("mix", include_str!("shaders/mix.wgsl")),
            load("output", include_str!("shaders/output.wgsl")),
        );
        let (layer_layout, mix_layout, output_layout) = (layout(&gpu, 1, 2), layout(&gpu, 1, 3), layout(&gpu, 0, 1));
        let samp = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            layer: pipeline(&gpu, &layer_code, "fs", &layer_layout, WORK, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), true),
            mix: pipeline(&gpu, &mix_code, "fs", &mix_layout, WORK, None, false),
            screen: pipeline(&gpu, &output_code, "screen", &output_layout, wgpu::TextureFormat::Rgba8Unorm, None, false),
            luma: pipeline(&gpu, &output_code, "luma", &output_layout, wgpu::TextureFormat::R8Unorm, None, false),
            chroma: pipeline(&gpu, &output_code, "chroma", &output_layout, wgpu::TextureFormat::Rg8Unorm, None, false),
            white: Picture::from_rgba(&gpu, [1, 1], &[255; 4]),
            media: Media::new(gpu.clone()),
            letters: Letters::new(gpu.clone()),
            effects: Effects::new(gpu.clone()),
            samp,
            layer_layout,
            mix_layout,
            output_layout,
            spare: vec![],
            gpu,
        }
    }

    /// The folder that every file name of the film starts from.
    pub fn set_root(&mut self, root: &Path) {
        self.media.set_root(root);
    }

    /// Draws a film frame and hands the picture to `finish`, which adds its own work to the same batch.
    pub(crate) fn draw(&mut self, film: &Film, frame: i64, size: [u32; 2], finish: impl FnOnce(&Self, &mut wgpu::CommandEncoder, &Picture)) -> Vec<Problem> {
        self.media.tick();
        let encoder = self.gpu.device.create_command_encoder(&Default::default());
        let mut job = Job { film, frame, seconds: film.seconds(frame), size, pixel: film.size[0] as f32 / size[0] as f32, encoder, problems: vec![] };
        for font in &film.fonts {
            if let Err(message) = self.letters.load(self.media.root().join(font)) {
                job.problems.push(Problem { line: None, file: None, message });
            }
        }
        self.spare.retain(|p| p.size == size);
        let b = film.background;
        let done =
            self.stack(&mut job, &film.layers, wgpu::Color { r: (b[0] * b[3]) as f64, g: (b[1] * b[3]) as f64, b: (b[2] * b[3]) as f64, a: b[3] as f64 });
        finish(self, &mut job.encoder, &done);
        self.spare.push(done);
        self.gpu.queue.submit([job.encoder.finish()]);
        job.problems.dedup();
        job.problems
    }

    /// Draws a film frame into an `Rgba8Unorm` texture.
    pub fn draw_to(&mut self, film: &Film, frame: i64, target: &Picture) -> Vec<Problem> {
        self.draw(film, frame, target.size, |me, encoder, picture| me.put(encoder, &me.screen, picture, &target.view))
    }

    /// Draws a film frame as Y and UV pictures for a video encoder.
    pub(crate) fn draw_yuv(&mut self, film: &Film, frame: i64, y: &Picture, uv: &Picture, copy: impl FnOnce(&mut wgpu::CommandEncoder)) -> Vec<Problem> {
        self.draw(film, frame, y.size, |me, encoder, picture| {
            me.put(encoder, &me.luma, picture, &y.view);
            me.put(encoder, &me.chroma, picture, &uv.view);
            copy(encoder);
        })
    }

    fn put(&self, encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, picture: &Picture, target: &wgpu::TextureView) {
        let group = self.group(&self.output_layout, &[], &[&picture.view]);
        pass(encoder, target, Some(wgpu::Color::BLACK), pipeline, &group, 3);
    }

    fn group(&self, layout: &wgpu::BindGroupLayout, uniforms: &[&wgpu::Buffer], pictures: &[&wgpu::TextureView]) -> wgpu::BindGroup {
        let mut resources: Vec<_> = uniforms.iter().map(|b| b.as_entire_binding()).collect();
        resources.push(wgpu::BindingResource::Sampler(&self.samp));
        resources.extend(pictures.iter().map(|v| wgpu::BindingResource::TextureView(v)));
        let entries: Vec<_> = resources.into_iter().enumerate().map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource }).collect();
        self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
    }

    fn take(&mut self, size: [u32; 2]) -> Picture {
        self.spare.pop().unwrap_or_else(|| Picture::new(&self.gpu, size, WORK, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING))
    }

    /// Draws layers from bottom to top over one colour.
    fn stack(&mut self, job: &mut Job, layers: &[Layer], start: wgpu::Color) -> Picture {
        let mut below = self.take(job.size);
        clear(&mut job.encoder, &below.view, start);
        let seconds = job.seconds;
        for layer in layers.iter().filter(|l| l.shows(seconds)) {
            let opacity = layer.opacity.number(job.frame).clamp(0.0, 1.0);
            if opacity <= 0.0 {
                continue;
            }
            let cut = match self.cut(job, layer) {
                Ok(cut) => cut,
                Err(message) => {
                    job.problems.push(problem(layer, message));
                    continue;
                }
            };
            if matches!(layer.kind, Kind::Adjustment {}) {
                if let Some(above) = self.run_effects(job, layer, &below) {
                    below = self.blend(job, below, above, opacity, 6, &cut);
                }
                continue;
            }
            // A plain layer goes straight onto the picture. Everything else is drawn alone first.
            if layer.blend == Blend::Normal && layer.effects.is_empty() {
                self.layer(job, layer, &below.view, opacity, &cut);
                continue;
            }
            let mut above = self.take(job.size);
            clear(&mut job.encoder, &above.view, wgpu::Color::TRANSPARENT);
            self.layer(job, layer, &above.view, 1.0, &cut);
            if let Some(done) = self.run_effects(job, layer, &above) {
                self.spare.push(std::mem::replace(&mut above, done));
            }
            below = self.blend(job, below, above, opacity, layer.blend as u32, &Cut::default());
        }
        below
    }

    fn blend(&mut self, job: &mut Job, below: Picture, above: Picture, opacity: f32, mode: u32, cut: &Cut) -> Picture {
        if mode == 6 && opacity >= 1.0 && cut.kind == 0 {
            self.spare.push(below);
            return above;
        }
        let out = self.take(job.size);
        let data = MixData {
            film: film_size(job.film),
            opacity,
            mode,
            mask: cut.kind,
            invert: cut.invert,
            pixel: job.pixel,
            pad: 0.0,
            place: cut.place,
            edge: [cut.edge[0], cut.edge[1], 0.0, 0.0],
        };
        let matte = cut.matte.as_ref().map_or(&self.white.view, |m| &m.view);
        let group = self.group(&self.mix_layout, &[&self.gpu.uniform(&data)], &[&below.view, &above.view, matte]);
        pass(&mut job.encoder, &out.view, Some(wgpu::Color::TRANSPARENT), &self.mix, &group, 3);
        self.spare.push(below);
        self.spare.push(above);
        out
    }

    /// Runs the effects of a layer. `None` when no effect changes the picture on this frame.
    fn run_effects(&mut self, job: &mut Job, layer: &Layer, start: &Picture) -> Option<Picture> {
        let mut now: Option<Picture> = None;
        for effect in &layer.effects {
            if effect.param("amount").is_some_and(|a| a.number(job.frame) <= 1e-4) {
                continue;
            }
            let pipeline = match self.effects.pipeline(effect) {
                Ok(p) => p,
                Err(message) => {
                    job.problems.push(Problem { line: effect.line, file: layer.file.clone(), message });
                    continue;
                }
            };
            let values = self.gpu.uniform(&values(effect, job.frame));
            let before = now.take();
            let mut last: Option<Picture> = None;
            for n in 0..effect.passes.max(1) {
                let out = self.take(job.size);
                let original = before.as_ref().unwrap_or(start);
                let data = FrameData {
                    film: film_size(job.film),
                    time: job.seconds as f32,
                    local: (job.seconds - layer.at) as f32,
                    frame: job.frame as f32,
                    pass: n as f32,
                    pixel: job.pixel,
                    pad: 0.0,
                };
                let group = self.group(&self.effects.layout, &[&self.gpu.uniform(&data), &values], &[&last.as_ref().unwrap_or(original).view, &original.view]);
                pass(&mut job.encoder, &out.view, Some(wgpu::Color::TRANSPARENT), &pipeline, &group, 3);
                self.spare.extend(last.replace(out));
            }
            self.spare.extend(before);
            now = last;
        }
        now
    }

    fn cut(&mut self, job: &Job, layer: &Layer) -> Result<Cut, String> {
        let n = job.frame;
        Ok(match &layer.mask {
            None => Cut::default(),
            Some(Mask::Shape { shape, position, size, radius, feather, invert }) => {
                let ([x, y], [w, h]) = (position.at::<2>(n), size.at::<2>(n));
                Cut {
                    kind: if *shape == MaskShape::Ellipse { 1 } else { 2 },
                    invert: u32::from(*invert),
                    place: [x, y, w, h],
                    edge: [radius.number(n), feather.number(n)],
                    matte: None,
                }
            }
            Some(Mask::Matte { matte, still, invert }) => {
                let picture = if *still {
                    self.media.still(matte)?
                } else {
                    // The matte of a clip runs in step with the clip.
                    let (seconds, rate, scale) = match &layer.kind {
                        Kind::Video { time, rate, .. } => (time.number(n) as f64, *rate, self.clip_scale(job, layer).unwrap_or(1.0)),
                        _ => (job.seconds - layer.at, None, 1.0),
                    };
                    self.media.frame(slot(layer, 1), matte, rate, seconds, scale)?
                };
                Cut { kind: 3, invert: u32::from(*invert), matte: Some(picture), ..Default::default() }
            }
        })
    }

    /// How large the clip must be to look sharp in this film. Smaller clips read faster.
    fn clip_scale(&mut self, job: &Job, layer: &Layer) -> Option<f64> {
        let Kind::Video { source, rate, zoom, size, fit, .. } = &layer.kind else { return None };
        let clip = self.media.clip(source, *rate).ok()?;
        let [w, h] = size.at::<2>(job.frame);
        let (a, b) = (w as f64 / clip.width as f64, h as f64 / clip.height as f64);
        let fill = if *fit == Fit::Cover { a.max(b) } else { a.min(b) };
        let need = fill * zoom.max() as f64 * layer.scale.max().abs().max(0.05) as f64;
        Some(if need > 0.8 { 1.0 } else { (need * 8.0).ceil() / 8.0 })
    }

    fn layer(&mut self, job: &mut Job, layer: &Layer, target: &wgpu::TextureView, opacity: f32, cut: &Cut) {
        let (n, film, pixel) = (job.frame, film_size(job.film), job.pixel);
        let scale = layer.scale.at::<2>(n);
        let angle = layer.rotation.number(n).to_radians();
        let base = |size: [f32; 2]| {
            let anchor = layer.anchor.at::<2>(n);
            BoxData {
                film,
                position: layer.position.at(n),
                anchor: [anchor[0] * size[0], anchor[1] * size[1]],
                scale,
                rect: [0.0, 0.0, size[0], size[1]],
                uv: [0.0, 0.0, 1.0, 1.0],
                size,
                turn: [angle.cos(), angle.sin()],
                kind: 0,
                mask: cut.kind,
                invert: cut.invert,
                stops: 0,
                opacity,
                radius: 0.0,
                stroke: 0.0,
                pixel,
                mask_place: cut.place,
                mask_edge: cut.edge,
                center: [0.5; 2],
                colors: [[0.0; 4]; 4],
            }
        };
        let drawn: Result<(), String> = match &layer.kind {
            Kind::Adjustment {} => Ok(()),
            Kind::Solid { color, size } => {
                let mut b = BoxData { kind: 1, ..base(size.at(n)) };
                b.colors[0] = color.at(n);
                self.quad(job, target, &b, None, cut);
                Ok(())
            }
            Kind::Rect { size, color, stroke, radius } => {
                let mut b = BoxData { kind: 1, radius: radius.number(n), stroke: stroke.number(n), ..base(size.at(n)) };
                b.colors[0] = color.at(n);
                self.quad(job, target, &b, None, cut);
                Ok(())
            }
            Kind::Ellipse { size, color, stroke } => {
                let mut b = BoxData { kind: 2, stroke: stroke.number(n), ..base(size.at(n)) };
                b.colors[0] = color.at(n);
                self.quad(job, target, &b, None, cut);
                Ok(())
            }
            Kind::Gradient { colors, shape, angle, center, size } => {
                let a = angle.number(n).to_radians();
                let linear = *shape == GradientShape::Linear;
                let mut b = BoxData {
                    kind: if linear { 3 } else { 4 },
                    stops: colors.len() as u32,
                    center: if linear { [a.cos(), a.sin()] } else { center.at(n) },
                    ..base(size.at(n))
                };
                for (to, from) in b.colors.iter_mut().zip(colors) {
                    *to = from.at(n);
                }
                self.quad(job, target, &b, None, cut);
                Ok(())
            }
            Kind::Image { source, fit, focus, zoom, size } => self.media.still(source).map(|p| {
                let b = framed(base(size.at(n)), p.size, *fit, focus.at(n), zoom.number(n), layer.anchor.at(n));
                self.quad(job, target, &b, Some(&p.view), cut);
            }),
            Kind::Video { source, fit, focus, zoom, size, time, rate } => {
                let scale = self.clip_scale(job, layer).unwrap_or(1.0);
                self.media.frame(slot(layer, 0), source, *rate, time.number(n) as f64, scale).map(|p| {
                    let b = framed(base(size.at(n)), p.size, *fit, focus.at(n), zoom.number(n), layer.anchor.at(n));
                    self.quad(job, target, &b, Some(&p.view), cut);
                })
            }
            Kind::Text(text) => {
                let missing = !self.letters.has(&text.font);
                self.words(job, layer, text, target, cut, &base);
                if missing { Err(format!("This computer has no font named '{}'. Another font takes its place", text.font)) } else { Ok(()) }
            }
            Kind::Group { layers } => {
                let picture = self.stack(job, layers, wgpu::Color::TRANSPARENT);
                let b = base(film);
                self.quad(job, target, &b, Some(&picture.view), cut);
                self.spare.push(picture);
                Ok(())
            }
        };
        if let Err(message) = drawn {
            job.problems.push(problem(layer, message));
        }
    }

    fn words(&mut self, job: &mut Job, layer: &Layer, text: &Text, target: &wgpu::TextureView, cut: &Cut, base: &impl Fn([f32; 2]) -> BoxData) {
        let n = job.frame;
        let block = self.letters.block(text, layer.scale.max().abs().clamp(0.1, 4.0) / job.pixel);
        for (i, part) in block.parts.iter().enumerate() {
            let start = match &text.starts {
                Some(s) => s.get(i).copied().unwrap_or_else(|| s.last().copied().unwrap_or(layer.at) + (i + 1 - s.len().min(i + 1)) as f64 * text.stagger),
                None => layer.at + i as f64 * text.stagger,
            };
            let fade = text.arrive == Arrive::Fade;
            let k = if text.reveal == Reveal::None {
                1.0
            } else if fade {
                // The part already shows on its first frame, so it comes together with a cut or a sound on that frame.
                let frames = n - job.film.frame_at(start) + 1;
                (frames as f64 / (text.reveal_time * job.film.fps).max(1.0)).clamp(0.0, 1.0) as f32
            } else {
                ((job.seconds - start) / text.reveal_time).clamp(0.0, 1.0) as f32
            };
            if k <= 0.0 && text.reveal != Reveal::None {
                continue;
            }
            let near = if fade { 0.0 } else { (1.0 - k).powi(4) }; // how far the part still is from its place
            let mut b = BoxData { kind: 5, stops: u32::from(part.colored), ..base(block.size) };
            if fade {
                b.opacity *= k;
                if b.turn[1] == 0.0 && !layer.position.moves(2) && !layer.scale.moves(2) {
                    // Whole pixels keep the edges of still letters sharp.
                    for i in 0..2 {
                        let corner = b.position[i] - b.anchor[i] * b.scale[i];
                        b.position[i] += (corner / b.pixel).round() * b.pixel - corner;
                    }
                }
            }
            let (grow, rise) = (1.0 + 0.03 * near, near * text.letter_size * 0.12);
            let [x, y, w, h] = part.rect;
            b.rect = [x - w * (grow - 1.0) / 2.0, y - h * (grow - 1.0) / 2.0 + rise, w * grow, h * grow];
            b.opacity *= ((1.0 - near) * 1.4).min(1.0);
            b.colors[0] = text.color.at(n);
            self.quad(job, target, &b, Some(&part.picture.view), cut);
        }
    }

    fn quad(&self, job: &mut Job, target: &wgpu::TextureView, data: &BoxData, picture: Option<&wgpu::TextureView>, cut: &Cut) {
        let matte = cut.matte.as_ref().map_or(&self.white.view, |m| &m.view);
        let group = self.group(&self.layer_layout, &[&self.gpu.uniform(data)], &[picture.unwrap_or(&self.white.view), matte]);
        pass(&mut job.encoder, target, None, &self.layer, &group, 4);
    }
}

/// The part of a picture that fills the box, or the box that holds the whole picture.
fn framed(mut b: BoxData, picture: [u32; 2], fit: Fit, focus: [f32; 2], zoom: f32, anchor: [f32; 2]) -> BoxData {
    let ([w, h], [pw, ph], zoom) = (b.size, picture.map(|v| v as f32), zoom.max(0.01));
    if fit == Fit::Contain {
        let k = (w / pw).min(h / ph);
        let size = [pw * k, ph * k];
        b.size = size;
        b.rect = [0.0, 0.0, size[0], size[1]];
        b.anchor = [anchor[0] * size[0], anchor[1] * size[1]];
        b.scale = b.scale.map(|s| s * zoom);
        return b;
    }
    let k = (w / pw).max(h / ph) * zoom;
    let (u, v) = ((w / (pw * k)).min(1.0), (h / (ph * k)).min(1.0)); // the visible part, 0 to 1
    b.uv = [(focus[0] - u / 2.0).clamp(0.0, 1.0 - u), (focus[1] - v / 2.0).clamp(0.0, 1.0 - v), u, v]; // never past the edge of the picture
    if zoom < 1.0 {
        // Smaller than the box: show the whole picture, in the middle of the box.
        let size = [(pw * k).min(w), (ph * k).min(h)];
        b.rect = [(w - size[0]) / 2.0, (h - size[1]) / 2.0, size[0], size[1]];
    }
    b
}

fn values(effect: &Effect, frame: i64) -> [[f32; 4]; MAX_PARAMS] {
    let mut out = [[0.0; 4]; MAX_PARAMS];
    for (to, p) in out.iter_mut().zip(&effect.params) {
        match p.width {
            1 => to[0] = p.track.number(frame),
            2 => to[..2].copy_from_slice(&p.track.at::<2>(frame)),
            _ => *to = p.track.at(frame),
        }
    }
    out
}

fn film_size(film: &Film) -> [f32; 2] {
    film.size.map(|v| v as f32)
}

/// A steady name for a layer, so its clip keeps one reader.
fn slot(layer: &Layer, part: u8) -> u64 {
    let mut h = DefaultHasher::new();
    (&layer.name, layer.line, layer.at.to_bits(), part).hash(&mut h);
    h.finish()
}

fn problem(layer: &Layer, message: String) -> Problem {
    Problem { line: layer.line, file: layer.file.clone(), message }
}

fn clear(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, color: wgpu::Color) {
    begin(encoder, view, wgpu::LoadOp::Clear(color));
}

fn begin<'a>(encoder: &'a mut wgpu::CommandEncoder, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn pass(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    start: Option<wgpu::Color>,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    corners: u32,
) {
    let mut p = begin(encoder, view, start.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear));
    p.set_pipeline(pipeline);
    p.set_bind_group(0, group, &[]);
    p.draw(0..corners, 0..1);
}
