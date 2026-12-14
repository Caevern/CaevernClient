use image::{DynamicImage, GenericImageView};

use crate::setup::assets::Assets;

pub struct TextureObject {
    pub texture: wgpu::Texture,
    pub texture_size: wgpu::Extent3d,
    pub texture_rgba: Vec<u8>,
    pub texture_width: u32,
    pub texture_height: u32,
}
impl TextureObject {
    pub fn create(path: &str, device: &wgpu::Device) -> Self {
        let texture_data = Assets::get(path).expect("Failed to load embedded texture");
        let img = image::load_from_memory(&texture_data.data).expect("Failed to load texture");
        println!("loaded {}", path);
        let texture_rgba = img.to_rgba8().to_vec();
        let (width, height) = img.dimensions();
        let texture_size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let texture: wgpu::Texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Texture"),
            size: texture_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        Self {
            texture,
            texture_size,
            texture_rgba,
            texture_width: width,
            texture_height: height,
        }
    }

    pub fn from_image(img: &DynamicImage, device: &wgpu::Device) -> Self {
        let texture_rgba = img.to_rgba8().into_raw();
        let (width, height) = img.dimensions();
        let texture_size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let texture: wgpu::Texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Texture"),
            size: texture_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        Self {
            texture,
            texture_size,
            texture_rgba,
            texture_width: width,
            texture_height: height,
        }
    }

    pub fn from_render_target(texture: wgpu::Texture, width: u32, height: u32) -> Self {
        Self {
            texture,
            texture_size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            texture_rgba: Vec::new(),
            texture_width: width,
            texture_height: height,
        }
    }

    pub fn replace_image(&mut self, image: &DynamicImage, queue: &wgpu::Queue) {
        self.texture_rgba = image.to_rgba8().into_raw();

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.texture_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * self.texture_width),
                rows_per_image: Some(self.texture_height),
            },
            self.texture_size,
        );
    }
}
