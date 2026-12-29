mod artwork;
mod catalog;
pub mod model;
pub mod render;
pub mod storage;

pub use artwork::ART;
pub use catalog::CATALOG;
use std::path::Path;

// User files belong outside a signed macOS bundle.
pub fn portable_dir(bin: &Path) -> &Path {
    if bin.ends_with("Contents/MacOS")
        && let Some(bundle) = bin.parent().and_then(Path::parent)
        && bundle.extension().is_some_and(|ext| ext == "app")
        && let Some(parent) = bundle.parent()
    {
        return parent;
    }
    bin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_files_stay_outside_the_app_bundle() {
        let root = Path::new("install");
        assert_eq!(
            portable_dir(&root.join("Orbit Card.app/Contents/MacOS")),
            root
        );
        assert_eq!(portable_dir(root), root);
    }
}
