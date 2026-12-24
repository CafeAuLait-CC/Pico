use pico::{
    batch::{self, Recipe},
    edit::Edit,
    files::{self, Export, Format},
    frames, transfer,
};
use std::{fs, io::Write};

fn pack(bytes: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(bytes).unwrap();
    out.finish().unwrap()
}

#[test]
fn compressed_path_preserves_geometry_paints_and_transfer() {
    let tmp = tempfile::tempdir().unwrap();
    let xml=br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="50"><rect fill="#345678" x="5" y="8" width="52" height="30"/></svg>"##;
    let path = tmp.path().join("icon.SVGZ");
    fs::write(&path, pack(xml)).unwrap();
    assert_eq!(
        batch::expand(vec![tmp.path().into()]).files,
        vec![path.clone()]
    );
    let frames::Input::Still(mut image) = frames::open(&path).unwrap() else {
        panic!()
    };
    assert_eq!(image.svg.as_deref().unwrap(), xml);
    let mut paints = pico::vector::Repaint::new(&image).unwrap();
    paints.change([0x34, 0x56, 0x78], [33, 66, 99]);
    image = paints
        .render()
        .unwrap()
        .edited(Edit::Resize((800, 500), false))
        .unwrap();
    let cfg = Export {
        format: Format::Svgz,
        ..Default::default()
    };
    let (file, preview) = cfg.preview(&image).unwrap();
    assert_eq!(preview.pixels[(100, 150)].0, [33, 66, 99, 255]);
    assert_eq!(preview.pixels[(0, 0)][3], 0);
    assert_eq!(preview.pixels.dimensions(), (800, 500));
    assert!(file.data.starts_with(&[31, 139]));
    let plain = Format::Svgz.text(&file.data, false).unwrap();
    assert!(plain.contains("<path"));
    let url = Format::Svgz.text(&file.data, true).unwrap();
    assert_eq!(Format::Svg.text(plain.as_bytes(), true).unwrap(), url);
    assert!(transfer::parse(&url).unwrap().pixels == preview.pixels);
    assert!(&files::raster(&file.data, None).unwrap() == preview.pixels.as_ref());
    let mut recipe = Recipe::default();
    recipe.plan.export = cfg;
    let parsed = Recipe::decode(&recipe.encode().unwrap()).unwrap();
    let output = parsed.plan.run(&path, tmp.path()).unwrap();
    assert!(output.path.ends_with("icon-Pico.svgz"));
    assert!(files::open(&output.path).unwrap().svg.is_some());
}

#[test]
fn bitmap_trace_and_preview_produce_consistent_svgz() {
    let mut image =
        files::decode(include_bytes!("../../assets/beacon.svg").to_vec(), true).unwrap();
    image.svg = None;
    let cfg = Export {
        format: Format::Svgz,
        ..Default::default()
    };
    let (file, preview) = cfg.preview(&image).unwrap();
    assert_eq!(file.data, cfg.encode(&image.pixels).unwrap());
    let xml = preview.svg.unwrap();
    assert_eq!(
        xml.as_ref(),
        &Export {
            format: Format::Svg,
            ..cfg
        }
        .encode(&image.pixels)
        .unwrap()
    );
    assert!(file.data.len() < xml.len());
    println!("{} → {} bytes", xml.len(), file.data.len());
}

#[test]
fn reject_bad_crc_extra_members_and_over_limit_svgz() {
    let bytes = pack(b"<svg/>");
    let mut corrupt = bytes.clone();
    let i = corrupt.len() - 8;
    corrupt[i] ^= 128;
    for data in [
        corrupt,
        pack(&bytes),
        bytes[..i].to_vec(),
        [bytes.clone(), bytes].concat(),
    ] {
        assert!(files::decode(data, true).is_err());
    }
    let huge = pack(&vec![b' '; (32 << 20) + 1]);
    assert!(
        files::decode(huge, true)
            .err()
            .unwrap()
            .to_string()
            .contains("32 MB")
    );
}
