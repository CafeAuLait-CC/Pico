//! Share a single test executable across feature modules to avoid linking GPUI for each suite.
#[path = "cases/adjustments.rs"]
mod adjustments;
#[path = "cases/backdrop.rs"]
mod backdrop;
#[path = "cases/collage.rs"]
mod collage;
#[path = "cases/colors.rs"]
mod colors;
#[path = "cases/filters.rs"]
mod filters;
#[path = "cases/folder.rs"]
mod folder;
#[path = "cases/geometry.rs"]
mod geometry;
#[path = "cases/indexed.rs"]
mod indexed;
#[path = "cases/jpeg.rs"]
mod jpeg;
#[path = "cases/line_art.rs"]
mod line_art;
#[path = "cases/marks.rs"]
mod marks;
#[cfg(target_os = "macos")]
#[path = "cases/pdf_input.rs"]
mod pdf_input;
#[path = "cases/pixel_svg.rs"]
mod pixel_svg;
#[path = "cases/ramp.rs"]
mod ramp;
#[path = "cases/refine.rs"]
mod refine;
#[path = "cases/scan.rs"]
mod scan;
#[path = "cases/sizing.rs"]
mod sizing;
#[path = "cases/slices.rs"]
mod slices;
#[path = "cases/stamp.rs"]
mod stamp;
#[path = "cases/tone.rs"]
mod tone;
#[path = "cases/trim.rs"]
mod trim;
#[path = "cases/vector.rs"]
mod vector;
#[path = "cases/webp.rs"]
mod webp;

#[path = "cases/stitch.rs"]
mod stitch;

#[path = "cases/naming.rs"]
mod naming;

#[path = "cases/print.rs"]
mod print;

#[path = "cases/metadata.rs"]
mod metadata;

#[path = "cases/brush.rs"]
mod brush;
#[path = "cases/profiles.rs"]
mod profiles;

#[path = "cases/crop.rs"]
mod crop;

#[path = "cases/alpha.rs"]
mod alpha;
#[path = "cases/frames.rs"]
mod frames;

#[cfg(target_os = "macos")]
#[test]
fn privacy_regions_expand_within_image_edges() {
    use pico::privacy::Kind;
    let size = (120, 80);
    assert!(Kind::Code.area(size, [0., 0., 0., 0.]).is_none());
    assert!(Kind::Face.area(size, [f64::NAN, 0., 0.6, 1.]).is_none());
    let b = Kind::Code.area(size, [0.8, 0.6, 1.1, 1.]).unwrap();
    assert_eq!(b.x + b.w, 120);
    assert_eq!(b.y + b.h, 80);
    let face = Kind::Face.area(size, [0.2, 0.1, 0.8, 0.9]).unwrap();
    assert_eq!(face.y, 0);
    assert!(face.x < 24 && face.x + face.w > 96);
    assert!(face.contains(60, 79));
}
#[path = "cases/compare.rs"]
mod compare;
#[path = "cases/defocus.rs"]
mod defocus;
#[path = "cases/icons.rs"]
mod icons;
#[path = "cases/outline.rs"]
mod outline;
#[path = "cases/recipe.rs"]
mod recipe;
#[path = "cases/remap.rs"]
mod remap;
#[path = "cases/variants.rs"]
mod variants;

#[path = "cases/animation.rs"]
mod animation;
#[path = "cases/svgz.rs"]
mod svgz;

#[path = "cases/qr.rs"]
mod qr;

#[path = "cases/duplicates.rs"]
mod duplicates;

#[path = "cases/grade.rs"]
mod grade;

#[path = "cases/poster.rs"]
mod poster;

#[path = "cases/folders.rs"]
mod folders;

#[path = "cases/table.rs"]
mod table;

#[path = "cases/metric.rs"]
mod metric;
