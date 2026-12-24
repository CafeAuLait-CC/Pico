//! A small allow-list for the file information view. Do not enumerate raw
//! metadata: fields like device serial numbers or coordinates aren't shown.
use std::{io::Read, path::Path};

#[derive(Debug, Default)]
pub struct Metadata {
    pub bytes: u64,
    pub format: String,
    pub details: Vec<(&'static str, String)>,
    pub dpi: Option<u16>,
    pub gps: bool,
}
impl Metadata {
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        anyhow::ensure!(len <= 256 << 20, tr!("文件过大"));
        let mut data = vec![];
        file.take(len).read_to_end(&mut data)?;
        let mut info = Self {
            bytes: data.len() as u64,
            format: image::guess_format(&data)
                .map(|v| format!("{v:?}").to_uppercase())
                .unwrap_or_else(|_| {
                    path.extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_uppercase()
                }),
            ..Default::default()
        };
        if info.format != "SVG" {
            #[cfg(target_os = "macos")]
            info.apple_properties(&data);
        }
        Ok(info)
    }
    pub fn length(&self) -> String {
        if self.bytes >= 1 << 20 {
            format!("{:.2} MB", self.bytes as f64 / 1048576.)
        } else {
            format!("{:.1} KB", self.bytes as f64 / 1024.)
        }
    }
}

#[cfg(target_os = "macos")]
impl Metadata {
    fn apple_properties(&mut self, bytes: &[u8]) {
        use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFString, CFType};
        use objc2_image_io::*;
        let data = CFData::from_bytes(bytes);
        // SAFETY: ImageIO retains the input data and returns CFString-keyed
        // property dictionaries. Downcast every value, including subtrees.
        unsafe {
            let Some(source) = CGImageSource::with_data(&data, None) else {
                return;
            };
            let index = source.primary_image_index();
            if index >= source.count() {
                return;
            }
            let Some(p) = source.properties_at_index(index, None) else {
                return;
            };
            let root = p.cast_unchecked::<CFString, CFType>();
            let group = |dict: &CFString| root.get(dict)?.downcast::<CFDictionary>().ok();
            let text = |d: &CFDictionary<CFString, CFType>, key: &CFString| {
                let raw = d.get(key)?.downcast_ref::<CFString>()?.to_string();
                let text = raw
                    .trim()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(90)
                    .collect::<String>();
                (!text.is_empty()).then_some(text)
            };
            let number = |d: &CFDictionary<CFString, CFType>, key: &CFString| {
                d.get(key)?
                    .downcast_ref::<CFNumber>()?
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0. && *v <= 1e6)
            };
            let mut add = |name, value: Option<String>| {
                if let Some(value) = value {
                    self.details.push((name, value))
                }
            };
            add(tr!("色彩模式"), text(root, kCGImagePropertyColorModel));
            add(tr!("色彩描述"), text(root, kCGImagePropertyProfileName));
            add(
                tr!("位深"),
                number(root, kCGImagePropertyDepth).map(|d| trf!("{d} 位")),
            );
            if let (Some(x), Some(y)) = (
                number(root, kCGImagePropertyDPIWidth),
                number(root, kCGImagePropertyDPIHeight),
            ) {
                if x.round() == y.round() {
                    add(tr!("分辨率"), Some(format!("{x:.0} DPI")));
                    if (1.0..=2400.).contains(&x.round()) {
                        self.dpi = Some(x.round() as u16);
                    }
                } else {
                    add(tr!("分辨率"), Some(format!("{x:.0} × {y:.0} DPI")));
                }
            }
            self.gps = group(kCGImagePropertyGPSDictionary).is_some();
            if let Some(tiff) = group(kCGImagePropertyTIFFDictionary) {
                let d = tiff.cast_unchecked::<CFString, CFType>();
                add(tr!("相机厂商"), text(d, kCGImagePropertyTIFFMake));
                add(tr!("相机型号"), text(d, kCGImagePropertyTIFFModel));
                add(tr!("软件"), text(d, kCGImagePropertyTIFFSoftware));
            }
            if let Some(exif) = group(kCGImagePropertyExifDictionary) {
                let d = exif.cast_unchecked::<CFString, CFType>();
                add(
                    tr!("拍摄时间"),
                    text(d, kCGImagePropertyExifDateTimeOriginal),
                );
                add(tr!("镜头"), text(d, kCGImagePropertyExifLensModel));
                add(
                    tr!("焦距"),
                    number(d, kCGImagePropertyExifFocalLength).map(|n| format!("{n} mm")),
                );
                add(
                    tr!("光圈"),
                    number(d, kCGImagePropertyExifFNumber).map(|n| format!("ƒ/{n}")),
                );
                add(
                    tr!("快门"),
                    number(d, kCGImagePropertyExifExposureTime).map(|n| {
                        if n < 0.5 {
                            format!("1/{:.0} s", 1. / n)
                        } else {
                            format!("{n} s")
                        }
                    }),
                );
            }
        }
    }
}
