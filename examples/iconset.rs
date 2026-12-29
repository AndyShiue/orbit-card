//! Rasterize the app mark at the sizes required by macOS iconutil.
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::{error::Error, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Expected iconset directory")?,
    );
    std::fs::create_dir_all(&out)?;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="-6 -6 76 76">{}<rect x="-6" y="-6" width="76" height="76" rx="18" fill="#0c172d"/><use xlink:href="#orbit"/></svg>"##,
        include_str!("../assets/marks.svg")
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;
    for size in [16, 32, 128, 256, 512] {
        for (suffix, density) in [("", 1), ("@2x", 2)] {
            let file = out.join(format!("icon_{size}x{size}{suffix}.png"));
            let side = size * density;
            let scale = side as f32 / tree.size().width();
            let mut canvas = Pixmap::new(side, side).unwrap();
            resvg::render(
                &tree,
                Transform::from_scale(scale, scale),
                &mut canvas.as_mut(),
            );
            canvas.save_png(file)?;
        }
    }
    Ok(())
}
