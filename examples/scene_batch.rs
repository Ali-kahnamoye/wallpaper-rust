use std::path::Path;

fn main() {
    let dir = Path::new(r"C:\Program Files (x86)\Steam\steamapps\workshop\content\431960");
    let entries = wallpaper_rust::library::scan_recursive(dir);
    let scenes: Vec<_> = entries.iter()
        .filter(|e| e.kind == wallpaper_rust::library::MediaKind::Scene)
        .collect();
    let mut ok = 0; let mut fail = 0; let mut animated = 0;
    for e in &scenes {
        match wallpaper_rust::scenerender::SceneRenderer::open(&e.path, 480, 270) {
            Ok(mut r) => {
                let f1 = r.render(1.0/30.0);
                let f2 = r.render(1.0/30.0);
                let f3 = r.render(1.0/30.0);
                let nonblank = f1.chunks_exact(4).any(|px| px[0] > 8 || px[1] > 8 || px[2] > 8);
                if f1.len() == 480*270*4 && nonblank {
                    ok += 1;
                    if f1 != f3 { animated += 1; }
                } else {
                    fail += 1;
                    println!("BLANK {} {}", e.workshop_id.clone().unwrap_or_default(), e.path.display());
                }
            }
            Err(err) => {
                fail += 1;
                println!("FAIL {} {}: {}", e.workshop_id.clone().unwrap_or_default(), e.title, err);
            }
        }
    }
    println!("scenes: {} ok, {} animated, {} failed", ok, animated, fail);
}
