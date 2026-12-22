mod app;
mod audio;
mod game;
mod gfx;
mod headless;

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--screenshot") {
        let out = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "/tmp/opencode/abuse3d.png".to_string());
        let frames = args
            .iter()
            .position(|a| a == "--frames")
            .and_then(|j| args.get(j + 1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(180);
        let overlay = args
            .iter()
            .position(|a| a == "--overlay")
            .and_then(|j| args.get(j + 1))
            .cloned()
            .unwrap_or_default();
        let level = args
            .iter()
            .position(|a| a == "--level")
            .and_then(|j| args.get(j + 1))
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1)
            .saturating_sub(1);
        let at = args
            .iter()
            .position(|a| a == "--at")
            .and_then(|j| args.get(j + 1))
            .and_then(|s| {
                let (x, y) = s.split_once(',')?;
                Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
            });
        headless::run(&out, frames, &overlay, level, at);
    } else {
        app::run();
    }
}
