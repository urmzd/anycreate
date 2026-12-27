//! The GPU device, and small helpers around it.

use anyhow::{Context, Result};
use wgpu::util::DeviceExt;

/// Debug builds of wgpu name each GPU object. On Linux, the Vulkan loader crashes when one thread sets a name while
/// another thread opens or closes an instance, and an export opens its own. So nothing here sets names.
pub fn flags() -> wgpu::InstanceFlags {
    wgpu::InstanceFlags::from_build_config().with_env() - wgpu::InstanceFlags::DEBUG
}

/// A shared GPU device. Cloning it is cheap.
#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// A device without a window, for export and tests.
    pub fn headless() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { flags: flags(), ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }),
        )
        .context("This computer has no GPU that the editor can use")?;
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("anycreate"),
            required_limits: wgpu::Limits { max_texture_dimension_2d: limits.max_texture_dimension_2d.min(16384), ..Default::default() },
            ..Default::default()
        }))
        .context("The GPU did not open")?;
        Ok(Self { device, queue })
    }

    pub(crate) fn uniform<T: bytemuck::Pod>(&self, value: &T) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(value),
            usage: wgpu::BufferUsages::UNIFORM,
        })
    }

    /// Runs GPU calls and returns the first error in them, in place of a crash.
    pub(crate) fn guarded<T>(&self, run: impl FnOnce() -> T) -> Result<T, String> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = run();
        match pollster::block_on(scope.pop()) {
            None => Ok(made),
            Some(e) => Err(e.to_string()),
        }
    }
}

/// A texture with its view.
pub struct Picture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub size: [u32; 2],
}

impl Picture {
    pub fn new(gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, size }
    }

    /// A picture from RGBA bytes. The colours must already hold their alpha.
    pub fn from_rgba(gpu: &Gpu, size: [u32; 2], bytes: &[u8]) -> Self {
        let made = Self::new(gpu, size, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        gpu.queue.write_texture(
            made.texture.as_image_copy(),
            bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None },
            wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        );
        made
    }

    pub(crate) fn bytes(&self) -> usize {
        self.size[0] as usize * self.size[1] as usize * 4
    }
}
