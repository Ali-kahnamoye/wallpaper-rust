use std::path::Path;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let p = Path::new(&args[1]);
    let pkg = wallpaper_rust::scene::ScenePackage::open(p).unwrap();
    let scene = pkg.get_json("scene.json").unwrap();
    let objs = scene.get("objects").and_then(|o| o.as_array()).map(|a| a.len()).unwrap_or(0);
    println!("objects: {objs}");
    for obj in scene.get("objects").and_then(|o| o.as_array()).into_iter().flatten().take(5) {
        println!("  name={:?} image={:?} particle={:?}",
            obj.get("name").and_then(|v| v.as_str()),
            obj.get("image").and_then(|v| v.as_str()),
            obj.get("particle").and_then(|v| v.as_str()));
        if let Some(img) = obj.get("image").and_then(|v| v.as_str()) {
            println!("    model present: {}", pkg.get(img).is_some());
            if let Some(m) = pkg.get_json(img) {
                if let Some(mat) = m.get("material").and_then(|v| v.as_str()) {
                    println!("    material: {mat} present={}", pkg.get(mat).is_some());
                    if let Some(mj) = pkg.get_json(mat) {
                        let tex = mj.pointer("/passes/0/textures/0").and_then(|v| v.as_str());
                        println!("    tex0: {tex:?}");
                    }
                }
            }
        }
    }
    // decode first .tex
    if let Some(tn) = pkg.list().into_iter().find(|n| n.ends_with(".tex")) {
        println!("first tex: {tn} -> {:?}", pkg.get(tn).and_then(wallpaper_rust::scene::SceneTexture::parse).map(|t| (t.width, t.height, t.rgba.len())));
    }
}
