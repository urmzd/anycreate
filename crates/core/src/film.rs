//! The film as plain data. The script makes it, the renderer reads it.

use serde::{Deserialize, Serialize};

/// A value for each frame of a span, or one value for the whole film.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Track {
    /// The film frame of the first value.
    pub from: i64,
    /// `N` numbers for each frame, one after the other.
    pub values: Vec<f32>,
    /// The seconds of the keys that made this track. The timeline shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<f64>,
}

impl Track {
    pub fn fixed<const N: usize>(value: [f32; N]) -> Self {
        Self { from: 0, values: value.to_vec(), keys: vec![] }
    }

    /// The value on a film frame. Before the first and after the last frame, the nearest value holds.
    pub fn at<const N: usize>(&self, frame: i64) -> [f32; N] {
        let count = (self.values.len() / N) as i64;
        let mut out = [0.0; N];
        if count > 0 {
            let i = (frame - self.from).clamp(0, count - 1) as usize * N;
            out.copy_from_slice(&self.values[i..i + N]);
        }
        out
    }

    pub fn number(&self, frame: i64) -> f32 {
        self.at::<1>(frame)[0]
    }

    pub fn moves(&self, width: usize) -> bool {
        self.values.len() > width
    }

    /// The largest value of a track with one number for each frame.
    pub fn max(&self) -> f32 {
        self.values.iter().copied().fold(f32::MIN, f32::max)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Film {
    pub size: [u32; 2],
    pub fps: f64,
    pub duration: f64,
    pub background: [f32; 4],
    pub loudness: f64,
    pub layers: Vec<Layer>,
    pub audio: Vec<Audio>,
    pub markers: Vec<Marker>,
    pub beats: Vec<Beats>,
    /// Font files of the packs that the film uses, from the folder of the film.
    #[serde(default)]
    pub fonts: Vec<String>,
    /// What a person can fill in, when the film is a template.
    #[serde(default)]
    pub inputs: Vec<Input>,
}

/// One thing that a template asks for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Input {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub about: String,
    pub value: serde_json::Value,
}

impl Film {
    pub fn frames(&self) -> i64 {
        ((self.duration * self.fps - 1e-6).ceil() as i64).max(1)
    }

    /// The frame that is on screen at a film second.
    pub fn frame_at(&self, seconds: f64) -> i64 {
        ((seconds * self.fps + 1e-4).floor() as i64).clamp(0, self.frames() - 1)
    }

    pub fn seconds(&self, frame: i64) -> f64 {
        frame as f64 / self.fps
    }

    /// Every layer from bottom to top, with its depth inside groups.
    pub fn walk(&self) -> Vec<(usize, &Layer)> {
        fn go<'a>(layers: &'a [Layer], depth: usize, out: &mut Vec<(usize, &'a Layer)>) {
            for layer in layers {
                out.push((depth, layer));
                if let Kind::Group { layers } = &layer.kind {
                    go(layers, depth + 1, out);
                }
            }
        }
        let mut out = vec![];
        go(&self.layers, 0, &mut out);
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    /// The line of the script that made the layer.
    pub line: Option<u32>,
    /// The line of the film that led here, through any helper functions.
    #[serde(default, skip_serializing)]
    pub called: Option<u32>,
    /// The file that holds the line, when it is not the film itself.
    #[serde(default)]
    pub file: Option<String>,
    pub at: f64,
    pub to: f64,
    pub on: bool,
    pub blend: Blend,
    pub position: Track,
    pub anchor: Track,
    pub scale: Track,
    pub rotation: Track,
    pub opacity: Track,
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub mask: Option<Mask>,
    /// The part of a pack that made this group, such as `basics/titleCard`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
}

impl Layer {
    pub fn shows(&self, seconds: f64) -> bool {
        self.on && seconds >= self.at - 1e-6 && seconds < self.to - 1e-6
    }

    /// The seconds of every key and hit of the layer, in order.
    pub fn key_times(&self) -> Vec<f64> {
        let own = [&self.position, &self.anchor, &self.scale, &self.rotation, &self.opacity];
        let mut times: Vec<f64> = own.iter().flat_map(|t| t.keys.iter().copied()).collect();
        times.extend(self.effects.iter().flat_map(|e| e.params.iter().flat_map(|p| p.track.keys.iter().copied())));
        match &self.kind {
            Kind::Video { time, zoom, focus, .. } => times.extend([time, zoom, focus].iter().flat_map(|t| t.keys.iter().copied())),
            Kind::Image { zoom, focus, .. } => times.extend([zoom, focus].iter().flat_map(|t| t.keys.iter().copied())),
            _ => {}
        }
        times.retain(|t| *t >= self.at - 1e-6 && *t <= self.to + 1e-6);
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        times
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Kind {
    Solid {
        color: Track,
        size: Track,
    },
    Gradient {
        colors: Vec<Track>,
        shape: GradientShape,
        angle: Track,
        center: Track,
        size: Track,
    },
    Video {
        source: String,
        fit: Fit,
        focus: Track,
        zoom: Track,
        size: Track,
        time: Track,
        #[serde(default)]
        rate: Option<f64>,
    },
    Image {
        source: String,
        fit: Fit,
        focus: Track,
        zoom: Track,
        size: Track,
    },
    Text(Text),
    Rect {
        size: Track,
        color: Track,
        stroke: Track,
        radius: Track,
    },
    Ellipse {
        size: Track,
        color: Track,
        stroke: Track,
    },
    Adjustment {},
    Group {
        layers: Vec<Layer>,
    },
}

impl Kind {
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Solid { .. } => "solid",
            Kind::Gradient { .. } => "gradient",
            Kind::Video { .. } => "video",
            Kind::Image { .. } => "image",
            Kind::Text(_) => "text",
            Kind::Rect { .. } => "rect",
            Kind::Ellipse { .. } => "ellipse",
            Kind::Adjustment {} => "adjustment",
            Kind::Group { .. } => "group",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Text {
    pub text: String,
    pub letter_size: f32,
    pub color: Track,
    pub font: String,
    pub weight: f32,
    pub italic: bool,
    pub align: Align,
    pub width: f32,
    pub line_height: f32,
    pub spacing: f32,
    pub upper: bool,
    pub reveal: Reveal,
    pub arrive: Arrive,
    pub stagger: f64,
    pub reveal_time: f64,
    #[serde(default)]
    pub starts: Option<Vec<f64>>,
}

macro_rules! choices {
    ($($name:ident { $($value:ident),+ })+) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name { $($value),+ }
    )+};
}
choices! {
    Blend { Normal, Add, Multiply, Screen, Overlay, Color }
    Fit { Cover, Contain }
    GradientShape { Linear, Radial }
    MaskShape { Ellipse, Rect }
    Align { Left, Center, Right }
    Reveal { None, Letters, Words, Lines }
    Arrive { Rise, Fade }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Mask {
    Matte { matte: String, still: bool, invert: bool },
    Shape { shape: MaskShape, position: Track, size: Track, radius: Track, feather: Track, invert: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: String,
    pub line: Option<u32>,
    pub passes: u32,
    pub params: Vec<Param>,
    /// WGSL of a `shader` effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The seconds of the hits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<f64>,
}

impl Effect {
    pub fn param(&self, name: &str) -> Option<&Track> {
        self.params.iter().find(|p| p.name == name).map(|p| &p.track)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    #[serde(flatten)]
    pub track: Track,
    /// Numbers for each frame: 1, 2 or 4.
    pub width: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Audio {
    pub source: String,
    pub name: String,
    pub line: Option<u32>,
    #[serde(default, skip_serializing)]
    pub called: Option<u32>,
    #[serde(default)]
    pub file: Option<String>,
    pub at: f64,
    pub to: f64,
    pub start: f64,
    pub speed: f64,
    /// Decibels.
    pub gain: Track,
    /// -1 is left, 1 is right.
    pub pan: Track,
    pub fade_in: f64,
    pub fade_out: f64,
    #[serde(rename = "loop")]
    pub again: bool,
    pub on: bool,
    pub duck: Option<Duck>,
    pub effects: Vec<Effect>,
}

/// Dips a sound while another one plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Duck {
    pub under: String,
    pub by: f64,
    pub before: f64,
    pub after: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Marker {
    pub at: f64,
    pub name: String,
    pub line: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Beats {
    pub offset: f64,
    pub length: f64,
    #[serde(default)]
    pub from: Option<f64>,
    #[serde(default)]
    pub to: Option<f64>,
}
