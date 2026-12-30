use gpui::{div, img, prelude::*, px, RenderImage};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// GPUI's texture format is BGRA, unlike image's in-memory RGBA.
pub fn render_image(mut image: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

pub struct IconCache {
    dir: PathBuf,
    cache: HashMap<String, Option<Arc<RenderImage>>>,
}
impl IconCache {
    pub fn new(icons_dir: PathBuf) -> Self {
        Self {
            dir: icons_dir,
            cache: HashMap::new(),
        }
    }
    pub fn image(&mut self, name: &str) -> Option<Arc<RenderImage>> {
        self.cache
            .entry(name.to_owned())
            .or_insert_with(|| {
                if std::path::Path::new(name).file_name()?.to_str()? != name {
                    return None;
                }
                Some(render_image(
                    image::open(self.dir.join(name)).ok()?.into_rgba8(),
                ))
            })
            .clone()
    }
    pub fn icon(&mut self, name: &str, size: f32) -> impl IntoElement {
        div()
            .size(px(size))
            .flex_none()
            .children(self.image(name).map(|i| img(i).size_full()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_missing_and_traversal_icon_names() {
        let mut cache = IconCache::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("missing"));
        assert!(cache.image("folder.png").is_none());
        assert!(cache.image("absent.png").is_none());
        assert!(cache.image("../icons/folder.png").is_none());
    }
}
