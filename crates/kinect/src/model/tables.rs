//! The engine's constants that depend on the three modulation frequencies and not on the unit, as OpenK4A
//! recorded them from Microsoft's engine (openk4a_depth_builtin.h), and OpenK4A's own measured constants.
//! Written digit for digit as recorded, so they can be compared with the source.
#![allow(clippy::excessive_precision)]

/// Output scale: one count of the 16-bit output is this fraction of a millimetre range unit.
pub(crate) const OUTPUT_SCALE: f32 = 1.52590219e-05;
pub(crate) const AB_MULTIPLIER: f32 = 0.666666687;
pub(crate) const AB_MIN_FREQ_THRESHOLD: f32 = 2.0;
pub(crate) const AB_SUM_THRESHOLD: f32 = 8.0;
pub(crate) const AB_RATIO_THRESHOLD: f32 = 0.400000006;
pub(crate) const MAX_CONF_SQ: f32 = 0.00308641978;
pub(crate) const REFLECTIVITY_MIN_THRESHOLD: f32 = 31450274.0;
pub(crate) const RADIAL_MIN: f32 = 50.0;
pub(crate) const RADIAL_MAX: f32 = 14000.0;
pub(crate) const INVALID_LUT_ENTRY: f32 = 65535.0;
pub(crate) const JBL_EXP_TERM: f32 = -3.60673761;
pub(crate) const CENTER_LOW_AB_THRESHOLD: f32 = 24.0;
pub(crate) const R_OFFSET: [f32; 2] = [-6.0, -6.0];
pub(crate) const R_SCALE: [f32; 2] = [11.0, 10.0];

/// The frequencies' multiples of their 9 MHz base (198, 189, 54 MHz); the tables below are for these.
pub(crate) const C_M: [f32; 3] = [22.0, 21.0, 6.0];
/// The two rounded phase combinations that index the de-alias table.
pub(crate) const C_T: [[f32; 3]; 2] = [[-3.0, 4.0, -3.0], [3.0, -2.0, -4.0]];
/// The inverse of the sensor's phase matrix, per frequency: three taps to the real and imaginary parts.
pub(crate) const INVERSE_R: [[f32; 3]; 3] =
    [[0.999610543, -0.501936018, -0.473801017], [0.984395266, -0.504113913, -0.472979873], [0.928773999, -0.472450405, -0.459121495]];
pub(crate) const INVERSE_I: [[f32; 3]; 3] =
    [[-0.0279065613, -0.855909586, 0.881846786], [-0.0219534636, -0.840648711, 0.863660157], [-0.00722023612, -0.799164295, 0.807321191]];

pub(crate) const DEALIAS_ENTRIES: usize = 128;
const X: f32 = INVALID_LUT_ENTRY;
/// The de-alias table: three wrap counts per entry, X where the combination is not a real distance.
#[rustfmt::skip]
pub(crate) const LUT: [f32; DEALIAS_ENTRIES * 3] = [
    X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,
    11.0,10.0,2.0,7.0,6.0,1.0,3.0,2.0,0.0,X,X,X,X,X,X,X,
    X,X,X,X,X,X,X,X,X,X,X,X,X,X,18.0,17.0,4.0,14.0,13.0,3.0,10.0,9.0,2.0,6.0,5.0,1.0,2.0,1.0,0.0,X,X,X,X,X,X,X,X,X,X,X,X,
    7.0,7.0,1.0,3.0,3.0,0.0,21.0,20.0,5.0,17.0,16.0,4.0,13.0,12.0,3.0,9.0,8.0,2.0,5.0,
    4.0,1.0,1.0,0.0,0.0,X,X,X,X,X,X,14.0,14.0,3.0,10.0,10.0,2.0,6.0,6.0,1.0,2.0,2.0,0.0,20.0,19.0,5.0,16.0,15.0,4.0,12.0,11.0,3.0,
    8.0,7.0,2.0,4.0,3.0,1.0,X,X,X,X,X,X,17.0,17.0,4.0,13.0,13.0,3.0,9.0,9.0,2.0,5.0,5.0,1.0,1.0,1.0,
    0.0,19.0,18.0,5.0,15.0,14.0,4.0,11.0,10.0,3.0,7.0,6.0,2.0,X,X,X,X,X,X,20.0,20.0,5.0,16.0,16.0,4.0,12.0,12.0,3.0,8.0,8.0,2.0,
    4.0,4.0,1.0,0.0,0.0,0.0,18.0,17.0,5.0,14.0,13.0,4.0,X,X,X,X,X,X,X,X,X,X,X,X,19.0,
    19.0,5.0,15.0,15.0,4.0,11.0,11.0,3.0,7.0,7.0,2.0,3.0,3.0,1.0,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,18.0,18.0,5.0,14.0,
    14.0,4.0,10.0,10.0,3.0,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,
    X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,
    0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,
    X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,X,0.0,0.0,
];

/// The speed of light the engine's distances are built on, in mm/s: in air (c / 1.000261). OpenK4A measured
/// the engine's radial output against it to 0.01 mm/m.
pub(crate) const ENGINE_LIGHT_SPEED_MM_PER_S: f64 = 2.9971413e11;

/// The phase correction's temperature term for a block without its own spatial records, measured by OpenK4A on
/// its camera (shortcut: such a block is refused for now, the term is kept for when one turns up).
#[allow(dead_code)]
pub(crate) const TEMP_SLOPE: f32 = 0.0099913086;
#[allow(dead_code)]
pub(crate) const TEMP_INTERCEPT: f32 = -0.2786280954;

/// Engine constants measured by OpenK4A against the engine's own masks, not found in the block: the wide
/// modes' reflectivity gate sits at three eighths of the narrow modes'.
pub(crate) const ORACLE_REFLECTIVITY_WFOV_SCALE: f32 = 0.375;
/// The IR is the sum of the three amplitudes times this, per mode, fitted to the engine's IR.
pub(crate) const ORACLE_IR_SCALE_NFOV_UNBINNED: f32 = 0.9522;
pub(crate) const ORACLE_IR_SCALE_NFOV_2X2BINNED: f32 = 0.9338;
pub(crate) const ORACLE_IR_SCALE_WFOV_2X2BINNED: f32 = 0.9382;
pub(crate) const ORACLE_IR_SCALE_WFOV_UNBINNED: f32 = 0.9434;

/// The last difference against Microsoft's engine, FITTED not derived: engine minus OpenK4A (radial) is
/// uniform across a frame and follows the laser temperature T as C_mode + K (T - T0)^2. Fitted on OpenK4A's
/// author's camera (laser 25.3 to 35.1 °C, rms 0.04 mm); no block record predicts it, so another unit may
/// want its own or none. About a millimetre, which visuals never see.
pub(crate) const FITTED_RESIDUAL_T0_C: f64 = 31.25;
pub(crate) const FITTED_RESIDUAL_K_MM_PER_C2: f64 = 0.0462;
pub(crate) const FITTED_RESIDUAL_NFOV_UNBINNED_MM: f64 = 0.168;
pub(crate) const FITTED_RESIDUAL_NFOV_2X2BINNED_MM: f64 = -0.125;
pub(crate) const FITTED_RESIDUAL_WFOV_2X2BINNED_MM: f64 = 1.414;
pub(crate) const FITTED_RESIDUAL_WFOV_UNBINNED_MM: f64 = 1.037;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dealias_table_is_the_engines() {
        // count, sum and invalid marks of openk4a_builtin_lut, so a typo in the transcription shows
        let sum: f64 = LUT.iter().map(|&v| v as f64).sum();
        assert_eq!(sum, 13_108_150.0);
        assert_eq!(LUT.iter().filter(|&&v| v == X).count(), 200);
    }
}
