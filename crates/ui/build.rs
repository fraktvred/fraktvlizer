//! The git commit the app is built from, for the head of every crash log entry (`engine::trail`).

fn main() {
    // a commit or checkout moves HEAD's log; nothing else changes the answer
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    // a build script runs at compile time, where engine::program (the reason for the lint) is not reachable
    #[allow(clippy::disallowed_methods)]
    let described = std::process::Command::new("git").args(["rev-parse", "--short", "HEAD"]).output();
    let commit = described
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|commit| commit.trim().to_string())
        .filter(|commit| !commit.is_empty())
        .unwrap_or_else(|| "commit unknown".into());
    println!("cargo:rustc-env=FRAKTVLIZER_COMMIT={commit}");
}
