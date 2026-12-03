// Track Sparks: boxes on the bright parts, each with its place in pixels over its corner; drawn by `track.wgsl`
fn track_look() -> TrackLook {
    return TrackLook(u.p.x, u.p.y, u.p.z, u.p.w, u.q[0].x, 0.0, 0.0, 0.0, u.q[0].y);
}
