//! Adds and removes big pictures over and over, printing memory: anything that keeps growing is a leak.
fn rss() -> String {
    std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmRSS")).unwrap_or("").to_string()
}
fn main() {
    let mut r = hearth_render::Renderer::headless(320, 240).expect("renderer");
    let px = vec![200u8; 2048 * 2048 * 4];
    let scene = hearth_render::Scene::default();
    for round in 0..6 {
        let ids: Vec<_> = (0..10).map(|_| r.add_texture(&px, 2048, 2048).expect("texture")).collect();
        let _ = r.render(&scene);
        for id in ids {
            r.remove_texture(id);
        }
        let _ = r.render(&scene);
        println!("round {round}: {}", rss());
    }
}
