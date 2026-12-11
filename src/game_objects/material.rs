#[derive(Clone)]
pub struct Material {
    pub texture: String,
    pub displacement: String,
    pub color: (f32, f32, f32),
    pub image: Option<image::DynamicImage>,
    pub image_data: Option<Vec<u8>>,
}
impl Material {
    pub fn from_texture(texture: &str) -> Self {
        Self {
            texture: texture.to_string(),
            displacement: "".to_string(),
            color: (1.0, 1.0, 1.0),
            image: None,
            image_data: None,
        }
    }

    pub fn from_color(color: (f32, f32, f32)) -> Self {
        Self {
            texture: "".to_string(),
            displacement: "".to_string(),
            color,
            image: None,
            image_data: None,
        }
    }

    pub fn set_image(&mut self, image: Option<image::DynamicImage>) {
        self.image = image;
    }

    pub fn set_image_data(&mut self, image_data: Vec<u8>) {
        self.image_data = Some(image_data);
    }

    pub fn set_displacement(&mut self, texture: &str) {
        self.displacement = texture.to_string();
    }

    pub fn get_texture(&self) -> &str {
        &self.texture
    }
    pub fn get_displacement(&self) -> Option<&str> {
        if !self.displacement.is_empty() {
            Some(&self.displacement)
        } else {
            None
        }
    }
}
