fn main() {
    let dir = std::path::Path::new(r"C:\Program Files (x86)\Steam\steamapps\workshop\content\431960");
    let entries = wallpaper_rust::library::scan_recursive(dir);
    let mut videos = 0; let mut scenes = 0; let mut images = 0;
    for e in &entries {
        match e.kind {
            wallpaper_rust::library::MediaKind::Video => videos += 1,
            wallpaper_rust::library::MediaKind::Scene => scenes += 1,
            wallpaper_rust::library::MediaKind::Image => images += 1,
        }
    }
    println!("total {} | videos {} | scenes {} | images {}", entries.len(), videos, scenes, images);
}
