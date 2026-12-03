// Track Field: fewer, larger boxes, some crossed corner to corner, joined and with dotted lines across the
// frame through pairs of them; drawn by `track.wgsl`
fn track_look() -> TrackLook {
    return TrackLook(u.p.x, u.p.y, u.p.z, u.p.w, 0.0, u.q[0].x, u.q[0].y, u.q[0].z, u.q[0].w);
}
