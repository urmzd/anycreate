//! Effect pipelines. Every effect is one WGSL function, built once and kept.

use crate::gpu::Gpu;
use native_editor_core::Effect;
use std::{collections::HashMap, rc::Rc};

const START: &str = include_str!("shaders/effect.wgsl");

macro_rules! sources {
    ($($name:literal),+ $(,)?) => { &[$(($name, include_str!(concat!("shaders/effects/", $name, ".wgsl")))),+] };
}
const SOURCES: &[(&str, &str)] =
    sources!["grade", "blur", "glow", "vignette", "grain", "shake", "punch", "twitch", "rush", "smear", "split", "sharpen", "key", "bars"];

/// The most options that one effect can have.
pub const MAX_PARAMS: usize = 16;

pub struct Effects {
    gpu: Gpu,
    pub layout: wgpu::BindGroupLayout,
    made: HashMap<String, Result<Rc<wgpu::RenderPipeline>, String>>,
}

impl Effects {
    pub fn new(gpu: Gpu) -> Self {
        let layout = crate::compositor::layout(&gpu, 2, 2);
        Self { gpu, layout, made: HashMap::new() }
    }

    pub fn pipeline(&mut self, effect: &Effect) -> Result<Rc<wgpu::RenderPipeline>, String> {
        let source = source(effect)?;
        if let Some(made) = self.made.get(&source) {
            return made.clone();
        }
        let gpu = self.gpu.clone();
        let made = gpu
            .guarded(|| {
                let module = gpu
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(&effect.kind), source: wgpu::ShaderSource::Wgsl(source.as_str().into()) });
                Rc::new(crate::compositor::pipeline(&gpu, &module, "fs", &self.layout, crate::compositor::WORK, None, false))
            })
            .map_err(|e| shader_error(&e, &source, effect));
        self.made.insert(source, made.clone());
        made
    }
}

/// The full shader: the shared start, the options as `P`, the effect, and the entry point.
fn source(effect: &Effect) -> Result<String, String> {
    if effect.params.len() > MAX_PARAMS {
        return Err(format!("A shader can have at most {} options", MAX_PARAMS - 1));
    }
    let body = match &effect.code {
        Some(code) => code.as_str(),
        None => SOURCES.iter().find(|(n, _)| *n == effect.kind).map(|(_, s)| *s).ok_or_else(|| format!("There is no effect '{}'", effect.kind))?,
    };
    let (mut fields, mut fill) = (String::new(), String::new());
    for (i, p) in effect.params.iter().enumerate() {
        let (kind, part) = match p.width {
            1 => ("f32", ".x"),
            2 => ("vec2f", ".xy"),
            _ => ("vec4f", ""),
        };
        fields += &format!("  {}: {kind},\n", p.name);
        fill += &format!("  P.{} = raw[{i}]{part};\n", p.name);
    }
    Ok(format!(
        "{START}\nstruct Options {{\n{fields}}};\nvar<private> P: Options;\n@fragment fn fs(v: Out) -> @location(0) vec4f {{\n{fill}  return effect(v.uv);\n}}\n{MARK}\n{body}\n"
    ))
}
const MARK: &str = "// ---- effect ----";

/// Names the line inside the person's own code, not inside the full shader.
fn shader_error(error: &str, source: &str, effect: &Effect) -> String {
    let before = source.split(MARK).next().map_or(0, |s| s.lines().count());
    let reason = error.lines().find_map(|l| l.split_once("error: ")).map_or("it does not compile", |(_, r)| r.trim());
    let line = error.lines().find_map(|l| l.split_once("wgsl:").and_then(|(_, p)| p.split(':').next()?.trim().parse::<usize>().ok()));
    match line.and_then(|l| l.checked_sub(before + 1)).filter(|l| *l > 0) {
        Some(l) => format!("{} line {l}: {reason}", effect.kind),
        None => format!("{}: {reason}", effect.kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_of_the_library_has_a_shader() {
        let mut library: Vec<_> = native_editor_core::LIB.effects.iter().map(|(n, _)| n).collect();
        let mut shaders: Vec<_> = SOURCES.iter().map(|(n, _)| *n).collect();
        library.sort_unstable();
        shaders.sort_unstable();
        assert_eq!(library, shaders);
    }
}
