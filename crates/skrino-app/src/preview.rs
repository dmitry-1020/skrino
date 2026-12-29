//! Display opaque captures without staging another full-size ColorImage.
use eframe::glow::{self, HasContext as _};
use egui::{Context, TextureHandle, TextureId};
use image::RgbaImage;

pub enum Preview {
    Managed(TextureHandle),
    Native { ctx: Context, id: TextureId },
}

impl Preview {
    pub fn new(ctx: &Context, frame: &mut eframe::Frame, image: &RgbaImage) -> Self {
        let size = [image.width() as usize, image.height() as usize];
        // Straight and premultiplied RGBA are identical for opaque images.
        if let Some(gl) = frame.gl()
            && image.as_raw().chunks_exact(4).fold(255, |a, p| a & p[3]) == 255
            && let Some(texture) = upload(gl, image)
        {
            ctx.plugin_or_default::<ReleaseTextures>();
            return Self::Native {
                ctx: ctx.clone(),
                id: frame.register_native_glow_texture(texture),
            };
        }
        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        Self::Managed(ctx.load_texture("skrino_preview", color, egui::TextureOptions::LINEAR))
    }

    pub fn id(&self) -> TextureId {
        match self {
            Self::Managed(handle) => handle.id(),
            Self::Native { id, .. } => *id,
        }
    }
}

// Registered textures belong to eframe. Schedule release AFTER the last
// paint (the final selection frame can still reference the dropped preview).
#[derive(Default)]
struct ReleaseTextures(Vec<TextureId>);

impl egui::Plugin for ReleaseTextures {
    fn debug_name(&self) -> &'static str {
        "skrino-preview"
    }
    fn output_hook(&mut self, output: &mut egui::FullOutput) {
        output.textures_delta.free.append(&mut self.0);
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        if let Self::Native { ctx, id } = self {
            ctx.plugin::<ReleaseTextures>().lock().0.push(*id);
        }
    }
}

fn upload(gl: &glow::Context, image: &RgbaImage) -> Option<glow::Texture> {
    let (w, h) = image.dimensions();
    // SAFETY: called during update on eframe's current GL context. This
    // app uses a single viewport and egui's default tightly packed rows.
    // The buffer stays live for the complete synchronous upload.
    unsafe {
        let limit = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32;
        if w == 0 || h == 0 || w > limit || h > limit {
            return None;
        }
        let previous = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
        let alignment = gl.get_parameter_i32(glow::UNPACK_ALIGNMENT);
        let texture = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        for filter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, filter, glow::LINEAR as i32);
        }
        for wrap in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, wrap, glow::CLAMP_TO_EDGE as i32);
        }
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w as i32,
            h as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(image.as_raw())),
        );
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, alignment);
        gl.bind_texture(glow::TEXTURE_2D, previous);
        if gl.get_error() != glow::NO_ERROR {
            gl.delete_texture(texture);
            return None;
        }
        Some(texture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_preview_is_freed_exactly_once_after_paint() {
        let ctx = Context::default();
        ctx.plugin_or_default::<ReleaseTextures>();
        let id = TextureId::User(123);
        let mut preview = Some(Preview::Native {
            ctx: ctx.clone(),
            id,
        });
        let output = ctx.run(Default::default(), |_| drop(preview.take()));
        assert_eq!(output.textures_delta.free, [id]);
        let output = ctx.run(Default::default(), |_| {});
        assert!(!output.textures_delta.free.contains(&id));
    }
}
