//! One mode's depth tables, built from the device's own calibration block and calibration document.
//!
//! OpenK4A's block path (openk4a_depth_model.c, block_expand): the per-pixel phase offsets (P0) and the
//! temperature terms come from the block, radial-to-Z and the illuminator's baseline from the lens, and the
//! de-alias tables and gates from the engine's constants (`model/tables.rs`), checked to be for the block's own
//! frequencies. The file and compiled-in table paths of OpenK4A are not ported: a block that lacks what a mode
//! needs is refused.

mod camera;
mod tables;

use std::f64::consts::PI;

use crate::calblock;
use crate::frame::{FrameInfo, Mode};
use camera::Camera;
pub(crate) use tables::*;

pub(crate) const WEIGHT_ENTRIES: usize = 1024;

/// A quarter of a degree moves the phase by 0.06 mm at the longest frequency: the threshold for rebuilding
/// the rotation as the sensor warms, the same step the SDK's own inertial rectifier uses.
const TEMPERATURE_STEP: f32 = 0.25;
/// The footer's temperature jumps by half a degree between frames on its own; the slow one is what matters.
const TEMPERATURE_SMOOTHING: f32 = 0.0625;

pub(crate) struct Model {
    pub width: usize,
    pub height: usize,
    pub binning: usize,
    pub reflectivity_min_threshold: f32,
    /// alpha, c_m and c_md: each frequency's millimetres per turn, its multiple of the base frequency, and that
    /// multiple normalised, for the confidence test.
    pub alpha: [f32; 3],
    pub c_m: [f32; 3],
    pub c_md: [f32; 3],
    /// Per frequency and pixel the phase correction's cosine then sine, rebuilt as the temperature moves.
    /// Shared, so a GPU decode can keep the table it uploaded until `rotation_built` moves on.
    pub rotate: std::sync::Arc<Vec<f32>>,
    /// Counts the rotation's rebuilds.
    pub rotation_built: u64,
    /// The cosine of each pixel's ray against the axis, in 1/65535.
    pub radial_to_z: Vec<u16>,
    /// Each pixel's ray as x / z and y / z (x right, y down, z ahead), NaN where the lens model gives none:
    /// a reading of z millimetres is the point (x z, y z, z).
    pub rays: Vec<[f32; 2]>,
    pub weight_table: [f32; WEIGHT_ENTRIES],
    pub weight_scale: f32,
    /// 1 inside the field of illumination; None when the block has no mask for the mode.
    pub mask: Option<Vec<u8>>,
    pub ir_scale: f32,
    /// Per pixel u.L / 2 for the illuminator baseline L, and |L|^2 / 4: the phase measures illuminator to scene
    /// to sensor, the output is the sensor's own distance. None when the block does not say where L is.
    pub ls_half_dot: Option<Vec<f32>>,
    pub ls_quarter_sq: f32,
    /// The fitted residual for this frame, in output units.
    pub fitted_residual_units: f32,

    theta: Vec<f32>,
    col_coeffs: Vec<f32>,
    row_coeffs: [f32; 3],
    temperature_slope: f32,
    temperature_intercept: f32,
    built_factor: f32,
    smoothed_temperature: Option<f32>,
    /// The laser temperature correction: per frequency and tap a polynomial in T / 100 giving turns.
    global_coeff: Option<[[[f32; 8]; 3]; 3]>,
    global_tcal: f32,
    global_offset: [f32; 3],
    smoothed_laser_temperature: Option<f32>,
    fitted_constant_mm: f64,
}

/// The block's own mode numbering, and the binning a k4a mode applies in software to the block's grid.
fn block_mode(mode: Mode) -> Option<u8> {
    match mode {
        Mode::NfovUnbinned | Mode::NfovBinned => Some(4),
        Mode::WfovBinned => Some(7),
        Mode::WfovUnbinned => Some(5),
        Mode::PassiveIr => None,
    }
}

impl Model {
    pub fn new(mode: Mode, block: &[u8], calibration_json: &str) -> Result<Model, String> {
        calblock::check(block)?;
        let block_mode = block_mode(mode).ok_or("passive IR has no depth tables")?;
        let (width, height) = mode.size();
        let (pixels, bin) = (width * height, mode.binning());

        let p0: Vec<_> = (0..3u8)
            .map(|f| {
                let p0 = calblock::find_p0(block, block_mode, f + 1)
                    .ok_or(format!("the calibration block has no P0 record for mode {block_mode} frequency {}", f + 1))?;
                if p0.rows != height * bin || p0.cols != width * bin || p0.row_coeff_count != 1 || p0.col_coeff_count < 1 {
                    return Err(format!("the P0 record for mode {block_mode} is {}x{}, not the grid expected", p0.cols, p0.rows));
                }
                // only the last column coefficient is set on the cameras seen so far; others are not guessed at
                if (0..p0.cols).any(|c| (0..p0.col_coeff_count - 1).any(|i| p0.col_coeff(c, i) != 0.0)) {
                    return Err("the P0 column coefficients use a term this decoder does not read".into());
                }
                Ok(p0)
            })
            .collect::<Result<_, String>>()?;
        let frequencies = [p0[0].freq_10khz, p0[1].freq_10khz, p0[2].freq_10khz];
        if frequencies != [19800, 18900, 5400] {
            return Err(format!("the block's frequencies {frequencies:?} (× 10 kHz) are not the ones the de-alias tables are for"));
        }

        // The spatial temperature model: per row a polynomial in row / rows plus a constant, per column a slope,
        // all scaled by 0.01 (T - base).
        let spatial: Vec<_> = (0..3u8)
            .map(|f| {
                calblock::find_spatial_temp(block, block_mode, f).filter(|s| {
                    s.rows == height * bin
                        && s.cols == width * bin
                        && s.freq_10khz == frequencies[f as usize]
                        && s.base_cal_temperature > -40.0
                        && s.base_cal_temperature < 120.0
                })
            })
            .collect::<Option<_>>()
            // shortcut: OpenK4A falls back to its recorded camera's tables here; refused until a camera needs it
            .ok_or("the calibration block has no spatial temperature records for this mode")?;
        let mut col_coeffs = vec![0.0f32; height * 3];
        for row in 0..height {
            for (f, s) in spatial.iter().enumerate() {
                let v = (row * bin) as f64 / s.rows as f64;
                let (mut value, mut power) = (0.0f64, 1.0f64);
                for &coeff in &s.column_temp_coeff[5..10] {
                    value += coeff as f64 * power;
                    power *= v;
                }
                col_coeffs[row * 3 + f] = (value + s.row_temp_coeff[1] as f64) as f32;
            }
        }
        let row_coeffs: [f32; 3] = std::array::from_fn(|f| spatial[f].row_temp_coeff[3] / spatial[f].cols as f32 * bin as f32);

        // theta = P0 in radians: row profile plus column profile, the mean over the 2x2 block for a binned mode,
        // taken on the circle.
        let mut theta = vec![0.0f32; 3 * pixels];
        for (f, p0) in p0.iter().enumerate() {
            let last = p0.col_coeff_count - 1;
            for row in 0..height {
                for column in 0..width {
                    let mut value = if bin == 1 {
                        p0.row_coeff(row, 0) as f64 + p0.col_coeff(column, last) as f64
                    } else {
                        let (mut cx, mut cy) = (0.0f64, 0.0f64);
                        for dy in 0..bin {
                            for dx in 0..bin {
                                let v = p0.row_coeff(row * bin + dy, 0) as f64 + p0.col_coeff(column * bin + dx, last) as f64;
                                cx += v.cos();
                                cy += v.sin();
                            }
                        }
                        cy.atan2(cx)
                    };
                    value %= 2.0 * PI;
                    if value < 0.0 {
                        value += 2.0 * PI;
                    }
                    theta[f * pixels + row * width + column] = value as f32;
                }
            }
        }

        let camera = Camera::from_json(calibration_json, mode)?;
        let rays: Vec<Option<[f32; 2]>> =
            (0..pixels).map(|pixel| camera.unproject((pixel % width) as f32, (pixel / width) as f32)).collect();
        if rays.iter().filter(|r| r.is_none()).count() > pixels / 2 {
            return Err("the camera calibration would not unproject most of the frame".into());
        }
        let radial_to_z = rays
            .iter()
            .map(|ray| {
                let scaled = ray.map_or(0.0, |[x, y]| 65535.0 / (1.0 + x as f64 * x as f64 + y as f64 * y as f64).sqrt() + 0.5);
                scaled.min(65535.0) as u16
            })
            .collect();
        let light = calblock::find_light_source(block, block_mode);
        let ls_half_dot = light.map(|l| {
            let [lx, ly, lz] = l.map(|v| v as f64);
            rays.iter()
                .map(|ray| {
                    ray.map_or(0.0, |[x, y]| {
                        let (x, y) = (x as f64, y as f64);
                        ((x * lx + y * ly + lz) / (1.0 + x * x + y * y).sqrt() * 0.5) as f32
                    })
                })
                .collect()
        });
        let ls_quarter_sq = light.map_or(0.0, |l| {
            let [lx, ly, lz] = l.map(|v| v as f64);
            ((lx * lx + ly * ly + lz * lz) * 0.25) as f32
        });

        let weight_table = std::array::from_fn(|i| {
            let cosine = -1.0 + 2.0 * i as f64 / (WEIGHT_ENTRIES - 1) as f64;
            (JBL_EXP_TERM as f64 * (1.0 - cosine)).exp() as f32
        });

        // Phase to millimetres from the frequencies the P0 records name: with f_k = M_k f_base (f_base their
        // greatest common divisor, 9 MHz), alpha_k = M_k c / (2 f_base sum(M^2)).
        let gcd = frequencies.iter().fold(0u32, |a, &b| {
            let (mut a, mut b) = (a, b as u32);
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a
        });
        let m = frequencies.map(|f| f as u32 / gcd);
        if m.map(|m| m as f32) != C_M {
            return Err(format!("the block's modulation frequencies {m:?} are not the multiples the de-alias tables are for"));
        }
        let sum_sq: f64 = m.iter().map(|&m| m as f64 * m as f64).sum();
        let f_base = gcd as f64 * 1.0e4;
        let alpha = m.map(|m| (m as f64 * ENGINE_LIGHT_SPEED_MM_PER_S / (2.0 * f_base * sum_sq)) as f32);
        let c_md = m.map(|m| (m as f64 / sum_sq) as f32);

        let wide = matches!(mode, Mode::WfovBinned | Mode::WfovUnbinned);
        let reflectivity_min_threshold =
            if wide { REFLECTIVITY_MIN_THRESHOLD * ORACLE_REFLECTIVITY_WFOV_SCALE } else { REFLECTIVITY_MIN_THRESHOLD };
        let (ir_scale, fitted_constant_mm) = match mode {
            Mode::NfovUnbinned => (ORACLE_IR_SCALE_NFOV_UNBINNED, FITTED_RESIDUAL_NFOV_UNBINNED_MM),
            Mode::NfovBinned => (ORACLE_IR_SCALE_NFOV_2X2BINNED, FITTED_RESIDUAL_NFOV_2X2BINNED_MM),
            Mode::WfovBinned => (ORACLE_IR_SCALE_WFOV_2X2BINNED, FITTED_RESIDUAL_WFOV_2X2BINNED_MM),
            Mode::WfovUnbinned | Mode::PassiveIr => (ORACLE_IR_SCALE_WFOV_UNBINNED, FITTED_RESIDUAL_WFOV_UNBINNED_MM),
        };

        // The field of illumination of the grid the mode decodes on; the binned NFOV mode has its own.
        let foi_mode = if mode == Mode::NfovBinned { 1 } else { block_mode };
        let mask = calblock::find_foi(block, foi_mode).filter(|foi| foi.rows == height && foi.cols == width).map(|foi| {
            let mut mask = vec![0u8; pixels];
            for row in 0..height {
                if let Some((first, last)) = foi.bounds(row) {
                    mask[row * width + first..=row * width + last.min(width - 1)].fill(1);
                }
            }
            mask
        });

        // The laser correction's records are the laser's, not the mode's: OpenK4A found the wide modes drift with
        // their own and not with the native NFOV mode's (4), so every mode takes those, its own only as fallback.
        let global_coeff = [4, block_mode].into_iter().find_map(|source| {
            let mut coeff = [[[0.0f32; 8]; 3]; 3];
            for (f, per_tap) in coeff.iter_mut().enumerate() {
                for (tap, slot) in per_tap.iter_mut().enumerate() {
                    let record = calblock::find_global_temp(block, source, (f * 3 + tap + 1) as u8).filter(|g| g.freq_index == f as u8)?;
                    *slot = record.phase_coeff;
                }
            }
            Some(coeff)
        });

        let temperature_intercept = -0.01 * spatial[0].base_cal_temperature;
        let mut model = Model {
            width,
            height,
            binning: bin,
            reflectivity_min_threshold,
            alpha,
            c_m: C_M,
            c_md,
            rotate: std::sync::Arc::new(vec![0.0; 3 * pixels * 2]),
            rotation_built: 0,
            radial_to_z,
            rays: rays.iter().map(|ray| ray.unwrap_or([f32::NAN; 2])).collect(),
            weight_table,
            weight_scale: ((WEIGHT_ENTRIES - 1) / 2) as f32,
            mask,
            ir_scale,
            ls_half_dot,
            ls_quarter_sq,
            fitted_residual_units: 0.0,
            theta,
            col_coeffs,
            row_coeffs,
            temperature_slope: 0.01,
            temperature_intercept,
            built_factor: 0.0,
            smoothed_temperature: None,
            global_coeff,
            global_tcal: spatial[0].base_cal_temperature,
            global_offset: [0.0; 3],
            smoothed_laser_temperature: None,
            fitted_constant_mm,
        };
        model.build_rotation(model.factor_for(0.0));
        Ok(model)
    }

    pub fn pixels(&self) -> usize {
        self.width * self.height
    }

    fn factor_for(&self, sensor_temp_c: f32) -> f32 {
        self.temperature_slope * sensor_temp_c + self.temperature_intercept
    }

    /// theta = P0 plus the spatial term scaled by the temperature factor, plus the laser correction; stored as
    /// its cosine and sine, since it is a constant per pixel between rebuilds.
    fn build_rotation(&mut self, factor: f32) {
        let pixels = self.pixels();
        // copies the table only while a GPU decode still holds the last one
        let rotate = std::sync::Arc::make_mut(&mut self.rotate);
        for f in 0..3 {
            let row_step = self.row_coeffs[f] * factor;
            for row in 0..self.height {
                let spatial = self.col_coeffs[row * 3 + f] * factor + self.global_offset[f];
                for column in 0..self.width {
                    let pixel = row * self.width + column;
                    let value = self.theta[f * pixels + pixel] + column as f32 * row_step + spatial;
                    let (sine, cosine) = sin_cos(value);
                    rotate[(f * pixels + pixel) * 2] = cosine;
                    rotate[(f * pixels + pixel) * 2 + 1] = sine;
                }
            }
        }
        self.built_factor = factor;
        self.rotation_built += 1;
    }

    /// Follows the frame's temperatures: rebuilds the rotation when they have moved far enough to show, and sets
    /// the frame's fitted residual.
    pub fn track_temperature(&mut self, frame: Option<FrameInfo>) {
        let Some(frame) = frame else { return };
        let smoothed = self.smoothed_temperature.map_or(frame.sensor_temp_c, |s| s + (frame.sensor_temp_c - s) * TEMPERATURE_SMOOTHING);
        self.smoothed_temperature = Some(smoothed);
        let factor = self.factor_for(smoothed);
        let moved = (factor - self.built_factor).abs();

        let mut wanted = self.global_offset;
        let mut moved_global = 0.0f32;
        if let Some(coeff) = &self.global_coeff {
            let laser =
                self.smoothed_laser_temperature.map_or(frame.laser_temp_c, |s| s + (frame.laser_temp_c - s) * TEMPERATURE_SMOOTHING);
            self.smoothed_laser_temperature = Some(laser);
            let x = laser as f64 / 100.0;
            let x0 = self.global_tcal as f64 / 100.0;
            for f in 0..3 {
                // The frequency follows its FIRST tap's polynomial (the engine's reference channel), not the mean of
                // the three: OpenK4A measured the mean leaving a drift of -0.27 mm per degree.
                let (mut at, mut at0, mut px, mut px0) = (0.0f64, 0.0f64, 1.0f64, 1.0f64);
                for &c in &coeff[f][0] {
                    at += c as f64 * px;
                    at0 += c as f64 * px0;
                    px *= x;
                    px0 *= x0;
                }
                wanted[f] = (-(at - at0) * 2.0 * PI) as f32;
                moved_global = moved_global.max((wanted[f] - self.global_offset[f]).abs());
            }
        }
        // a quarter of a millimetre at the longest frequency is worth a rebuild
        if moved > TEMPERATURE_STEP * self.temperature_slope || moved_global > 2.0e-3 {
            self.global_offset = wanted;
            self.build_rotation(factor);
        }

        let t = self.smoothed_laser_temperature.map_or(FITTED_RESIDUAL_T0_C, |t| t as f64);
        let dt = t - FITTED_RESIDUAL_T0_C;
        let mm = self.fitted_constant_mm + FITTED_RESIDUAL_K_MM_PER_C2 * dt * dt;
        self.fitted_residual_units = (mm / (65535.0 * OUTPUT_SCALE as f64)) as f32;
    }
}

/// The colour camera seen from the depth camera: where a point the depth measured falls on a picture of
/// the colour camera, for colouring it.
pub struct ColourCamera {
    lens: Camera,
    /// Depth camera to colour camera: a row-major rotation, then a translation in millimetres.
    rotation: [f32; 9],
    translation: [f32; 3],
}

impl ColourCamera {
    /// From the calibration document, for pictures of `size` (4:3 or 16:9, any scale).
    pub fn from_json(json: &str, size: (usize, usize)) -> Result<ColourCamera, String> {
        let lens = Camera::colour_from_json(json, size)?;
        let document: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the calibration document: {e}"))?;
        let cameras = document["CalibrationInformation"]["Cameras"].as_array().ok_or("the calibration document has no cameras")?;
        // each pose is world to camera, a rotation (row-major) and a translation in metres, as OpenK4A reads them
        let pose = |purpose: &str| -> Result<([f32; 9], [f32; 3]), String> {
            let camera = cameras.iter().find(|c| c["Purpose"] == purpose).ok_or(format!("the calibration has no {purpose}"))?;
            let floats = |key: &str| -> Vec<f32> {
                camera["Rt"][key].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect()).unwrap_or_default()
            };
            let (rotation, translation) = (floats("Rotation"), floats("Translation"));
            let rotation: [f32; 9] = rotation.try_into().map_err(|_| format!("the {purpose} pose's rotation is not nine numbers"))?;
            let translation: [f32; 3] =
                translation.try_into().map_err(|_| format!("the {purpose} pose's translation is not three numbers"))?;
            Ok((rotation, translation.map(|t| t * 1000.0)))
        };
        let (depth_rotation, depth_translation) = pose("CALIBRATION_CameraPurposeDepth")?;
        let (colour_rotation, colour_translation) = pose("CALIBRATION_CameraPurposePhotoVideo")?;
        // depth to colour = world to colour after depth to world (the depth pose inverted: its rotation transposed)
        let row = |m: &[f32; 9], r: usize| [m[r * 3], m[r * 3 + 1], m[r * 3 + 2]];
        let column = |m: &[f32; 9], c: usize| [m[c], m[3 + c], m[6 + c]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // depth to world: rotation Dᵀ, translation -Dᵀ d
        let depth_to_world: [f32; 9] = std::array::from_fn(|at| depth_rotation[(at % 3) * 3 + at / 3]);
        let back: [f32; 3] = std::array::from_fn(|r| -dot(row(&depth_to_world, r), depth_translation));
        let rotation = std::array::from_fn(|at| dot(row(&colour_rotation, at / 3), column(&depth_to_world, at % 3)));
        let translation = std::array::from_fn(|r| dot(row(&colour_rotation, r), back) + colour_translation[r]);
        Ok(ColourCamera { lens, rotation, translation })
    }

    /// The pixel of a colour picture that the point `p` of the depth camera (millimetres, x right, y down,
    /// z ahead) falls on; None behind the colour camera or outside its lens.
    pub fn pixel_of(&self, p: [f32; 3]) -> Option<[f32; 2]> {
        let r = &self.rotation;
        let at = |row: usize| r[row * 3] * p[0] + r[row * 3 + 1] * p[1] + r[row * 3 + 2] * p[2] + self.translation[row];
        let (x, y, z) = (at(0), at(1), at(2));
        if z <= 0.0 {
            return None;
        }
        self.lens.pixel(x / z, y / z)
    }
}

/// Apple's merged sincos, which OpenK4A calls so every build and its Metal pass read the same table: it differs
/// from separate sinf and cosf in the last place for some arguments.
#[cfg(target_vendor = "apple")]
fn sin_cos(value: f32) -> (f32, f32) {
    #[repr(C)]
    struct SinCos {
        sin: f32,
        cos: f32,
    }
    unsafe extern "C" {
        fn __sincosf_stret(value: f32) -> SinCos;
    }
    // SAFETY: a pure libm function of one float.
    let SinCos { sin, cos } = unsafe { __sincosf_stret(value) };
    (sin, cos)
}

#[cfg(not(target_vendor = "apple"))]
fn sin_cos(value: f32) -> (f32, f32) {
    (value.sin(), value.cos())
}
