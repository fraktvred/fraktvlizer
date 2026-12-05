//! The depth camera's lens, from the device's calibration document: per-mode intrinsics and unprojection.

use super::*;

/// The depth camera's Brown-Conrady (or Rational 6KT) lens in one mode's pixels, or the colour camera's
/// in one picture's.
pub(super) struct Camera {
    cx: f32,
    cy: f32,
    fx: f32,
    fy: f32,
    k: [f32; 6],
    codx: f32,
    cody: f32,
    p1: f32,
    p2: f32,
    metric_radius: f32,
    rational: bool,
}

impl Camera {
    /// The depth camera of the calibration JSON (the depth processor's READ_CALIBRATION_DATA document), in the
    /// pixels of `mode`.
    pub fn from_json(json: &str, mode: Mode) -> Result<Camera, String> {
        let document: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the calibration document: {e}"))?;
        let cameras = document["CalibrationInformation"]["Cameras"].as_array().ok_or("the calibration document has no cameras")?;
        // very old firmware names the cameras by purpose only
        let depth = cameras
            .iter()
            .find(|c| c["Location"] == "CALIBRATION_CameraLocationD0")
            .or_else(|| cameras.iter().find(|c| c["Purpose"] == "CALIBRATION_CameraPurposeDepth"))
            .ok_or("the calibration document has no depth camera")?;
        if depth["SensorWidth"] != 1024 || depth["SensorHeight"] != 1024 {
            return Err("the depth calibration is not for the 1024 x 1024 sensor".into());
        }
        // The document is unitized and corner-centred; a mode's pixels are its binned sensor size less its crop,
        // centred on the pixel.
        let (binned, crop_x, crop_y) = match mode {
            Mode::NfovBinned => (512.0, 96.0, 90.0),
            Mode::NfovUnbinned => (1024.0, 192.0, 180.0),
            Mode::WfovBinned => (512.0, 0.0, 0.0),
            Mode::WfovUnbinned | Mode::PassiveIr => (1024.0, 0.0, 0.0),
        };
        Camera::lens(depth, "depth", (binned, binned), (crop_x, crop_y))
    }

    /// The colour camera of the calibration JSON in the pixels of a `width` × `height` picture of it, 4:3
    /// or 16:9 (any size: a picture scaled down keeps its place). The document is for the 4:3 sensor; a
    /// 16:9 picture is that scaled to its width with an eighth of the height cut off at the top and the
    /// bottom, as OpenK4A's calibration for a colour resolution takes it (1080p: 1920 × 1440, 180 off).
    pub fn colour_from_json(json: &str, (width, height): (usize, usize)) -> Result<Camera, String> {
        let document: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the calibration document: {e}"))?;
        let cameras = document["CalibrationInformation"]["Cameras"].as_array().ok_or("the calibration document has no cameras")?;
        let colour = cameras
            .iter()
            .find(|c| c["Location"] == "CALIBRATION_CameraLocationPV0")
            .or_else(|| cameras.iter().find(|c| c["Purpose"] == "CALIBRATION_CameraPurposePhotoVideo"))
            .ok_or("the calibration document has no colour camera")?;
        if colour["SensorWidth"].as_u64().zip(colour["SensorHeight"].as_u64()).is_none_or(|(w, h)| w * 3 != h * 4) {
            return Err("the colour calibration is not for a 4:3 sensor".into());
        }
        let (width, height) = (width as f32, height as f32);
        let binned_height = width * 3.0 / 4.0;
        if (binned_height - height).abs() > 1.0 && (width * 9.0 / 16.0 - height).abs() > 1.0 {
            return Err(format!("a colour picture of {width} x {height} is neither 4:3 nor 16:9"));
        }
        Camera::lens(colour, "colour", (width, binned_height), (0.0, (binned_height - height) / 2.0))
    }

    /// The lens of one camera of the document in the pixels of its sensor scaled to `binned` less `crop`.
    fn lens(camera: &serde_json::Value, which: &str, binned: (f32, f32), crop: (f32, f32)) -> Result<Camera, String> {
        let rational = match camera["Intrinsics"]["ModelType"].as_str() {
            Some("CALIBRATION_LensDistortionModelBrownConrady") => false,
            Some("CALIBRATION_LensDistortionModelRational6KT") => true,
            other => return Err(format!("the {which} camera's lens model {other:?} is not readable")),
        };
        let parameters: Vec<f32> = camera["Intrinsics"]["ModelParameters"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect())
            .unwrap_or_default();
        if parameters.len() < 14 {
            return Err(format!("the {which} camera has {} lens parameters, not 14", parameters.len()));
        }
        // a radius of zero means the fit did not estimate it; the SDK takes the 120° field of view's
        let metric_radius = camera["MetricRadius"].as_f64().map_or(0.0, |r| r as f32);
        let metric_radius = if metric_radius <= 0.0001 { 1.7 } else { metric_radius };
        let p = &parameters;
        Ok(Camera {
            cx: p[0] * binned.0 - crop.0 - 0.5,
            cy: p[1] * binned.1 - crop.1 - 0.5,
            fx: p[2] * binned.0,
            fy: p[3] * binned.1,
            k: [p[4], p[5], p[6], p[7], p[8], p[9]],
            codx: p[10],
            cody: p[11],
            p2: p[12],
            p1: p[13],
            metric_radius,
            rational,
        })
    }

    /// The pixel a ray (x / z, y / z) falls on; None outside the lens.
    pub fn pixel(&self, x: f32, y: f32) -> Option<[f32; 2]> {
        self.project(x, y).map(|(uv, _)| uv)
    }

    /// The lens model and its Jacobian, the SDK's own arithmetic. None outside the metric radius.
    fn project(&self, x: f32, y: f32) -> Option<([f32; 2], [f32; 4])> {
        let [k1, k2, k3, k4, k5, k6] = self.k;
        let (p1, p2) = (self.p1, self.p2);
        let xp = x - self.codx;
        let yp = y - self.cody;
        let xp2 = xp * xp;
        let yp2 = yp * yp;
        let xyp = xp * yp;
        let rs = xp2 + yp2;
        if rs > self.metric_radius * self.metric_radius {
            return None;
        }
        let rss = rs * rs;
        let rsc = rss * rs;
        let a = 1.0 + k1 * rs + k2 * rss + k3 * rsc;
        let b = 1.0 + k4 * rs + k5 * rss + k6 * rsc;
        let bi = if b != 0.0 { 1.0 / b } else { 1.0 };
        let d = a * bi;
        let tangential = if self.rational { 1.0 } else { 2.0 };
        let xp_d = xp * d + ((rs + 2.0 * xp2) * p2 + tangential * xyp * p1);
        let yp_d = yp * d + ((rs + 2.0 * yp2) * p1 + tangential * xyp * p2);
        let uv = [(xp_d + self.codx) * self.fx + self.cx, (yp_d + self.cody) * self.fy + self.cy];

        let dudrs = k1 + 2.0 * k2 * rs + 3.0 * k3 * rss;
        let dvdrs = k4 + 2.0 * k5 * rs + 3.0 * k6 * rss;
        let dddrs_2 = (dudrs * b - a * dvdrs) * (bi * bi) * 2.0;
        let xp_dddrs_2 = xp * dddrs_2;
        let yp_xp_dddrs_2 = yp * xp_dddrs_2;
        let jacobian = [
            self.fx * (d + xp * xp_dddrs_2 + 6.0 * xp * p2 + tangential * yp * p1),
            self.fx * (yp_xp_dddrs_2 + 2.0 * yp * p2 + tangential * xp * p1),
            self.fy * (yp_xp_dddrs_2 + 2.0 * xp * p1 + tangential * yp * p2),
            self.fy * (d + yp * yp * dddrs_2 + 6.0 * yp * p1 + tangential * xp * p2),
        ];
        Some((uv, jacobian))
    }

    /// The normalised ray (x, y at z = 1) through pixel (u, v): Newton's method on the lens model, as the SDK
    /// does. None where it does not converge or falls outside the lens.
    pub fn unproject(&self, u: f32, v: f32) -> Option<[f32; 2]> {
        let [k1, k2, k3, k4, k5, k6] = self.k;
        let xp_d = (u - self.cx) / self.fx - self.codx;
        let yp_d = (v - self.cy) / self.fy - self.cody;
        let rs = xp_d * xp_d + yp_d * yp_d;
        let rss = rs * rs;
        let rsc = rss * rs;
        let a = 1.0 + k1 * rs + k2 * rss + k3 * rsc;
        let b = 1.0 + k4 * rs + k5 * rss + k6 * rsc;
        let ai = if a != 0.0 { 1.0 / a } else { 1.0 };
        let di = ai * b;
        let mut xy = [xp_d * di, yp_d * di];
        // first-order correction for the tangential terms
        let two_xy = 2.0 * xy[0] * xy[1];
        let xx = xy[0] * xy[0];
        let yy = xy[1] * xy[1];
        xy[0] -= (yy + 3.0 * xx) * self.p2 + two_xy * self.p1;
        xy[1] -= (xx + 3.0 * yy) * self.p1 + two_xy * self.p2;
        xy[0] += self.codx;
        xy[1] += self.cody;

        let mut best = [0.0f32; 2];
        let mut best_err = 3.0e38f32;
        for pass in 0..20 {
            let (projected, j) = self.project(xy[0], xy[1])?;
            let err_x = u - projected[0];
            let err_y = v - projected[1];
            let err = err_x * err_x + err_y * err_y;
            if err >= best_err {
                xy = best;
                break;
            }
            best_err = err;
            best = xy;
            if pass == 19 || best_err < 1e-22 {
                break;
            }
            let inverse = 1.0 / (j[0] * j[3] - j[1] * j[2]);
            xy[0] += inverse * j[3] * err_x + -inverse * j[1] * err_y;
            xy[1] += -inverse * j[2] * err_x + inverse * j[0] * err_y;
        }
        (best_err <= 1e-6).then_some(xy)
    }
}
