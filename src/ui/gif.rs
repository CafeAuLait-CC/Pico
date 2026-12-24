//! A cached binary-alpha version of an immutable, bounded preview. The
//! original texture is still used for extracting frames or switching formats.
use super::*;
#[derive(Default)]
pub(super) struct GifProof(std::sync::OnceLock<Arc<RenderImage>>);

impl GifProof {
    pub fn image(&self, tex: &Texture, transparent: bool) -> Arc<RenderImage> {
        if !transparent || tex.opaque {
            return tex.data.clone();
        }
        self.0
            .get_or_init(|| {
                let size = tex.data.size(0);
                let mut bgra = tex.data.as_bytes(0).expect("frame texture").to_vec();
                for p in bgra.as_chunks_mut::<4>().0 {
                    if p[3] < 128 { *p = [0; 4] } else { p[3] = 255 }
                }
                let img =
                    RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bgra).unwrap();
                Arc::new(RenderImage::new([image::Frame::new(img)]))
            })
            .clone()
    }
    pub fn release(&mut self, cx: &mut Cx) {
        if let Some(data) = self.0.take() {
            cx.drop_image(data, None)
        }
    }
}
