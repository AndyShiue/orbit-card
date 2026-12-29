//! One read-only set of images for the editor, preview and exports.
use base64::{Engine, engine::general_purpose::STANDARD};
use resvg::{
    tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform},
    usvg,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::LazyLock,
};

pub struct Artwork {
    pub images: HashMap<String, Pixmap>,
    pub folder: PathBuf,
    pub custom: usize,
    pub skipped: Vec<String>,
}

pub static ART: LazyLock<Artwork> = LazyLock::new(|| {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|exe| icon_folder(exe.parent()?, std::env::home_dir().as_deref()))
        .unwrap_or_default();
    Artwork::load(folder)
});

fn icon_folder(bin: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let root = crate::portable_dir(bin);
    let portable = root.join("assets").join("icons");
    if portable.is_dir() {
        return Some(portable);
    }

    // Gatekeeper can launch a .app from a different temporary mount each time.
    // Use the same per-user location for Finder launches and --render.
    if root != bin {
        return home
            .filter(|path| path.is_absolute())
            .map(|path| path.join("Library/Application Support/OrbitCard/assets/icons"));
    }

    // Development builds share the checkout's collection.
    let project = match bin.file_name().and_then(|n| n.to_str()) {
        Some("dist") => bin.parent(),
        Some("debug" | "release") => bin
            .parent()
            .filter(|dir| dir.ends_with("target"))
            .and_then(Path::parent),
        _ => None,
    };
    if let Some(root) = project
        && root.join("Cargo.toml").is_file()
        && root.join("assets/catalog.json").is_file()
    {
        return Some(root.join("assets").join("icons"));
    }
    Some(portable)
}

impl Artwork {
    pub fn load(folder: PathBuf) -> Self {
        // Only the top-level IDs in our own SVG are eligible for PNG overrides.
        let mut opts = usvg::Options::default();
        opts.fontdb_mut()
            .load_font_data(include_bytes!("../assets/SpaceGrotesk-Bold.ttf").to_vec());
        let sheet = usvg::Tree::from_str(include_str!("../assets/symbols.svg"), &opts)
            .expect("built-in symbols");
        let mut images = HashMap::new();
        let mut custom = 0;
        let mut skipped = vec![];
        for node in sheet.root().children() {
            let key = node.id();
            let name = format!("{key}.png");
            if !folder.as_os_str().is_empty() {
                match File::open(folder.join(&name)).and_then(|file| read_png(file, key)) {
                    Ok(image) => {
                        custom += 1;
                        images.insert(key.to_owned(), image);
                        continue;
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => skipped.push(name),
                }
            }
            images.insert(key.to_owned(), symbol(node));
        }
        Self {
            images,
            folder,
            custom,
            skipped,
        }
    }

    // Send only decoded, size-bounded pixels to the editor. File metadata and
    // unrelated PNGs in the local folder never enter the HTML or the saved JSON.
    pub fn thumbnails(&self) -> HashMap<&str, String> {
        self.images
            .iter()
            .map(|(key, image)| {
                let thumb = scaled_down(image, 128);
                let bytes = thumb
                    .as_ref()
                    .unwrap_or(image)
                    .encode_png()
                    .expect("thumbnail");
                (key.as_str(), STANDARD.encode(bytes))
            })
            .collect()
    }
}

// All built-in symbols occupy 64-unit cells. Keep their intentional padding
// when resvg positions a single node relative to its painted bounds.
fn symbol(node: &usvg::Node) -> Pixmap {
    let scale = if node.id() == "game_logo" { 8 } else { 3 };
    let mut image = Pixmap::new(64 * scale, 64 * scale).unwrap();
    let bounds = node.abs_layer_bounding_box().expect("painted symbol");
    let origin = node.abs_transform();
    let transform = Transform::from_scale(scale as f32, scale as f32)
        .pre_translate(bounds.x() - origin.tx, bounds.y() - origin.ty);
    resvg::render_node(node, transform, &mut image.as_mut()).expect("painted symbol");
    image
}

fn read_png(file: File, key: &str) -> io::Result<Pixmap> {
    const MAX_BYTES: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Limit dimensions before the decoder allocates a pixel buffer.
    let mut decoder = png::Decoder::new(&bytes[..]);
    let header = decoder.read_header_info().map_err(io::Error::other)?;
    if header.width.max(header.height) > 2048 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let image = Pixmap::decode_png(&bytes).map_err(io::Error::other)?;
    let max = if key == "game_logo" { 640 } else { 512 };
    Ok(scaled_down(&image, max).unwrap_or(image))
}

fn scaled_down(image: &Pixmap, limit: u32) -> Option<Pixmap> {
    let side = image.width().max(image.height());
    if side <= limit {
        return None;
    }
    let scale = limit as f32 / side as f32;
    let dimension = |n: u32| ((n as f32 * scale).round() as u32).max(1);
    let mut out = Pixmap::new(dimension(image.width()), dimension(image.height())).unwrap();
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    out.draw_pixmap(
        0,
        0,
        image.as_ref(),
        &paint,
        Transform::from_scale(scale, scale),
        None,
    );
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn all_built_in_symbols_work_without_an_icons_folder() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("missing");
        let art = Artwork::load(folder.clone());
        assert!(!folder.exists());
        assert_eq!(art.custom, 0);
        assert!(art.skipped.is_empty());
        let docs = include_str!("../assets/ARTWORK.md");
        let names = docs.lines().filter(|s| s.ends_with(".png` |")).count();
        assert_eq!(art.images.len(), names);
        for (key, image) in &art.images {
            assert!(docs.contains(&format!("`{key}.png`")), "{key}");
            assert!(image.pixels().iter().any(|p| p.alpha() > 0), "{key}");
        }
        let catalog = &*crate::catalog::CATALOG;
        for item in catalog.darwinium.iter().chain(&catalog.logits) {
            // The gradient alone must not pass as an illustrated tile.
            let tile = &art.images[&item.sprite];
            let bright = tile
                .pixels()
                .iter()
                .filter(|p| p.red().max(p.green()).max(p.blue()) > 220)
                .count();
            assert!(bright > 100, "missing drawing for {}", item.sprite);
        }
    }

    #[test]
    fn only_valid_named_pngs_reach_the_editor() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path();
        let defaults = Artwork::load(folder.to_owned());
        let mut replacement = Pixmap::new(70, 35).unwrap();
        replacement.fill(resvg::tiny_skia::Color::from_rgba8(0, 255, 0, 255));
        for name in ["rank.png", "unknown.png", "owned.png"] {
            replacement.save_png(folder.join(name)).unwrap();
        }
        fs::write(folder.join("idea.png"), b"broken").unwrap();
        Pixmap::new(2049, 1)
            .unwrap()
            .save_png(folder.join("amoeba.png"))
            .unwrap();
        File::create(folder.join("badge_ocean.png"))
            .unwrap()
            .set_len(8 * 1024 * 1024 + 1)
            .unwrap();
        let art = Artwork::load(folder.to_owned());
        assert_eq!(art.custom, 1);
        assert_eq!(art.skipped.len(), 3);
        assert_eq!(art.images.len(), defaults.images.len());
        assert!(!art.images.contains_key("unknown") && !art.images.contains_key("owned"));
        for key in ["idea", "amoeba", "badge_ocean", "game_logo"] {
            assert_eq!(art.images[key], defaults.images[key]);
        }
        let images = art.thumbnails();
        let decode =
            |key: &str| Pixmap::decode_png(&STANDARD.decode(&images[key]).unwrap()).unwrap();
        assert_eq!(decode("rank"), replacement);
        assert_eq!(decode("idea").width(), 128);
        assert_eq!(art.images["rank"], replacement);
    }

    #[test]
    fn mac_bundle_uses_the_same_icons_after_translocation() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("Users/Nova");
        let icons = home.join("Library/Application Support/OrbitCard/assets/icons");
        let bundle = Path::new("Orbit Card.app/Contents/MacOS");
        let installed = temp.path().join("Applications").join(bundle);
        let mounted = temp
            .path()
            .join("private/var/folders/tmp/T/AppTranslocation");
        let first = mounted.join("first/d").join(bundle);
        let second = mounted.join("second/d").join(bundle);
        assert_eq!(icon_folder(&first, None), None);
        assert_eq!(icon_folder(&first, Some(&home)).as_ref(), Some(&icons));
        fs::create_dir_all(&icons).unwrap();
        Pixmap::new(32, 32)
            .unwrap()
            .save_png(icons.join("metabits.png"))
            .unwrap();
        for bin in [&installed, &first, &second] {
            let folder = icon_folder(bin, Some(&home)).unwrap();
            assert_eq!(folder, icons);
            let art = Artwork::load(folder);
            assert_eq!(art.custom, 1);
            assert_eq!(art.images["metabits"].width(), 32);
        }
        assert!(!mounted.exists());
    }

    #[test]
    fn mac_bundle_respects_an_existing_portable_folder_even_when_empty() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("Orbit Card");
        let portable = base.join("assets/icons");
        fs::create_dir_all(&portable).unwrap();
        let bin = base.join("Orbit Card.app/Contents/MacOS");
        assert_eq!(icon_folder(&bin, Some(temp.path())), Some(portable));
    }

    #[test]
    fn portable_overrides_win_even_when_empty() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let local = root.join("assets/icons");
        fs::create_dir_all(&local).unwrap();
        for name in ["dist", "target/release", "target/debug", "other"] {
            let bin = root.join(name);
            assert_eq!(icon_folder(&bin, None).unwrap(), bin.join("assets/icons"));
        }
        fs::write(root.join("Cargo.toml"), "").unwrap();
        fs::write(root.join("assets/catalog.json"), "{}").unwrap();
        for name in ["dist", "target/release", "target/debug"] {
            let bin = root.join(name);
            assert_eq!(icon_folder(&bin, None).unwrap(), local);
            let portable = bin.join("assets/icons");
            fs::create_dir_all(&portable).unwrap();
            assert_eq!(icon_folder(&bin, None).unwrap(), portable);
        }
        assert_eq!(
            icon_folder(&root.join("other"), None).unwrap(),
            root.join("other/assets/icons")
        );
    }
}
