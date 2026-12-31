/// Color space conversion matrices and utilities.
///
/// All matrices are row-major: output[i] = dot(matrix[i], input).
/// Source: IEC 61966-2-1 (sRGB), ICC profiles, CIE standards.

/// sRGB → CIE XYZ (D65), assuming linear input.
/// Matches Python colour-science 4-digit precision for exact parity.
pub const SRGB_TO_XYZ: [[f32; 3]; 3] = [
    [0.4124, 0.3576, 0.1805],
    [0.2126, 0.7152, 0.0722],
    [0.0193, 0.1192, 0.9505],
];

/// f64 variants for the calibration chain (Python parity).
pub const SRGB_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.4124, 0.3576, 0.1805],
    [0.2126, 0.7152, 0.0722],
    [0.0193, 0.1192, 0.9505],
];
pub const PROPHOTO_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.7976749, 0.1351917, 0.0313534],
    [0.2880402, 0.7118741, 0.0000857],
    [0.0000000, 0.0000000, 0.8252100],
];
pub const REC2020_TO_XYZ_F64: [[f64; 3]; 3] = [
    [
        0.63695804830129099,
        0.14461690358620841,
        0.16888097516417205,
    ],
    [
        0.26270021201126692,
        0.67799807151887115,
        0.059301716469861938,
    ],
    [0.0, 0.028072693049087445, 1.0609850577107907],
];
// Bit-exact match with colour-science (Python `repr` decimals
// round-trip to the same f64 bits in Rust's correctly-rounded parser).
pub const ACES_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.9525523959, 0.0, 9.36786e-05],
    [0.3439664498, 0.7281660966, -0.0721325464],
    [0.0, 0.0, 1.0088251844],
];

/// f64 XYZ → RGB matrices (inverses of the *_TO_XYZ_F64 matrices),
/// matching colour-science exactly. colour-science stores the sRGB
/// matrix at the IEC 61966-2-1 standard 4-decimal precision — using
/// the high-precision inverse here produces ~1e-5 of drift in the
/// scan stage.
pub const XYZ_TO_SRGB_F64: [[f64; 3]; 3] = [
    [3.2406, -1.5372, -0.4986],
    [-0.9689, 1.8758, 0.0415],
    [0.0557, -0.204, 1.057],
];
pub const XYZ_TO_PROPHOTO_F64: [[f64; 3]; 3] = [
    [1.346, -0.2556, -0.0511],
    [-0.5446, 1.5082, 0.0205],
    [0.0, 0.0, 1.2123],
];
pub const XYZ_TO_REC2020_F64: [[f64; 3]; 3] = [
    [
        1.7166511879712687,
        -0.35567078377639255,
        -0.25336628137365996,
    ],
    [
        -0.66668435183248886,
        1.6164812366349386,
        0.015768545813911142,
    ],
    [
        0.017639857445310794,
        -0.042770613257808537,
        0.94210312123547413,
    ],
];
pub const XYZ_TO_ACES_F64: [[f64; 3]; 3] = [
    [1.0498110175, 0.0, -9.74845e-05],
    [-0.4959030231, 1.3733130458, 0.0982400361],
    [0.0, 0.0, 0.9912520182],
];

/// Adobe RGB (1998) → CIE XYZ (D65), linear input.
pub const ADOBE_RGB_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.5767309, 0.1855540, 0.1881852],
    [0.2973769, 0.6273491, 0.0752741],
    [0.0270343, 0.0706872, 0.9911085],
];

/// CIE XYZ (D65) → Adobe RGB (1998) linear.
pub const XYZ_TO_ADOBE_RGB_F64: [[f64; 3]; 3] = [
    [2.0413690, -0.5649464, -0.3446944],
    [-0.9692660, 1.8760108, 0.0415560],
    [0.0134474, -0.1183897, 1.0154096],
];

/// Adobe RGB (1998) → CIE XYZ (D65), f32.
pub const ADOBE_RGB_TO_XYZ: [[f32; 3]; 3] = [
    [0.5767309, 0.1855540, 0.1881852],
    [0.2973769, 0.6273491, 0.0752741],
    [0.0270343, 0.0706872, 0.9911085],
];

/// CIE XYZ (D65) → Adobe RGB (1998), f32.
pub const XYZ_TO_ADOBE_RGB: [[f32; 3]; 3] = [
    [2.0413690, -0.5649464, -0.3446944],
    [-0.9692660, 1.8760108, 0.0415560],
    [0.0134474, -0.1183897, 1.0154096],
];

/// Display P3 (P3-D65, SMPTE EG 432-1) → CIE XYZ (D65), linear input.
pub const DISPLAY_P3_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.486570948648216, 0.265667693169093, 0.198217285234362],
    [0.228974564069749, 0.691738521836506, 0.079286914093745],
    [0.0, 0.045113381858903, 1.043944368900976],
];

/// CIE XYZ (D65) → Display P3 (P3-D65), linear.
pub const XYZ_TO_DISPLAY_P3_F64: [[f64; 3]; 3] = [
    [2.493496911941426, -0.931383617919124, -0.402710784450717],
    [-0.829488969561575, 1.762664060318347, 0.023624685841944],
    [0.035845830243784, -0.076172389268042, 0.956884524007687],
];

/// Sony S-Gamut3.Cine → CIE XYZ (D65), linear input.
pub const SGAMUT3_CINE_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.599083920758327, 0.248925516115424, 0.102446490177921],
    [0.215075820115588, 0.885068501743728, -0.100144321859316],
    [-0.032065849544506, -0.027658390679492, 1.148781990983876],
];

/// CIE XYZ (D65) → Sony S-Gamut3.Cine, linear.
pub const XYZ_TO_SGAMUT3_CINE_F64: [[f64; 3]; 3] = [
    [1.846778969289912, -0.525986122968658, -0.210545211387851],
    [-0.444153262903147, 1.259442902808137, 0.149399972888465],
    [0.040855421196205, 0.015640889310408, 0.868207248698917],
];

/// Canon Cinema Gamut → CIE XYZ (D65), linear input.
pub const CANON_CINEMA_GAMUT_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.716049646551520, 0.129683477875740, 0.104722802624412],
    [0.261261357525555, 0.869642145754960, -0.130903503280515],
    [-0.009676346575021, -0.236481636126349, 1.335215733461248],
];

/// CIE XYZ (D65) → Canon Cinema Gamut, linear.
pub const XYZ_TO_CANON_CINEMA_GAMUT_F64: [[f64; 3]; 3] = [
    [1.489818274932183, -0.260895902183742, -0.142426521777401],
    [-0.458166574469273, 1.261627783050228, 0.159623631629965],
    [-0.070349667722502, 0.221557667225638, 0.776181603627104],
];

/// Fujifilm F-Gamut (same primaries as BT.2020) → CIE XYZ (D65), linear input.
pub const FGAMUT_TO_XYZ_F64: [[f64; 3]; 3] = REC2020_TO_XYZ_F64;
/// CIE XYZ (D65) → Fujifilm F-Gamut, linear.
pub const XYZ_TO_FGAMUT_F64: [[f64; 3]; 3] = XYZ_TO_REC2020_F64;

/// Panasonic V-Gamut → CIE XYZ (D65), linear input (Panasonic V-Log/V-Gamut spec v1.0).
pub const VGAMUT_TO_XYZ_F64: [[f64; 3]; 3] = [
    [0.679644, 0.152211, 0.118600],
    [0.260686, 0.774894, -0.035580],
    [-0.009310, -0.004612, 1.102980],
];

/// CIE XYZ (D65) → Panasonic V-Gamut linear (Panasonic V-Log/V-Gamut spec v1.0).
pub const XYZ_TO_VGAMUT_F64: [[f64; 3]; 3] = [
    [1.589012, -0.313204, -0.180965],
    [-0.534053, 1.396011, 0.102458],
    [0.011179, 0.003194, 0.905535],
];

/// CIE XYZ (D65) → sRGB linear.
/// Exact inverse of the 4-digit SRGB_TO_XYZ above.
pub const XYZ_TO_SRGB: [[f32; 3]; 3] = [
    [3.2406255, -1.5372080, -0.4986286],
    [-0.9689307, 1.8757561, 0.0415175],
    [0.0557101, -0.2040211, 1.0569959],
];

/// ProPhoto RGB → CIE XYZ (D50).
pub const PROPHOTO_TO_XYZ: [[f32; 3]; 3] = [
    [0.7976749, 0.1351917, 0.0313534],
    [0.2880402, 0.7118741, 0.0000857],
    [0.0000000, 0.0000000, 0.8252100],
];

/// CIE XYZ (D50) → ProPhoto RGB.
pub const XYZ_TO_PROPHOTO: [[f32; 3]; 3] = [
    [1.3459433, -0.2556075, -0.0511118],
    [-0.5445989, 1.5081673, 0.0205351],
    [0.0000000, 0.0000000, 1.2118128],
];

/// Rec. 2020 → CIE XYZ (D65).
pub const REC2020_TO_XYZ: [[f32; 3]; 3] = [
    [0.6369580, 0.1446169, 0.1688810],
    [0.2627002, 0.6779981, 0.0593017],
    [0.0000000, 0.0280727, 1.0609851],
];

/// CIE XYZ (D65) → Rec. 2020.
pub const XYZ_TO_REC2020: [[f32; 3]; 3] = [
    [1.7166512, -0.3556708, -0.2533663],
    [-0.6666844, 1.6164812, 0.0157685],
    [0.0176399, -0.0427706, 0.9421031],
];

/// ACES AP0 (ACES2065-1) → CIE XYZ (D60-ish, ACES white).
pub const ACES_TO_XYZ: [[f32; 3]; 3] = [
    [0.9525524, 0.0000000, 0.0000937],
    [0.3439664, 0.7281661, -0.0721325],
    [0.0000000, 0.0000000, 1.0088252],
];

/// CIE XYZ → ACES AP0.
pub const XYZ_TO_ACES: [[f32; 3]; 3] = [
    [1.0498110, 0.0000000, -0.0000974],
    [-0.4959030, 1.3733131, 0.0982400],
    [0.0000000, 0.0000000, 0.9912520],
];

/// CAT02 forward matrix (XYZ → LMS).
pub const CAT02_FORWARD: [[f32; 3]; 3] = [
    [0.7328, 0.4296, -0.1624],
    [-0.7036, 1.6975, 0.0061],
    [0.0030, 0.0136, 0.9834],
];

/// CAT02 inverse matrix (LMS → XYZ).
pub const CAT02_INVERSE: [[f32; 3]; 3] = [
    [1.096124, -0.278869, 0.182745],
    [0.454369, 0.473533, 0.072098],
    [-0.009628, -0.005698, 1.015326],
];

/// CIE D50 white point (XYZ, Y=1).
pub const D50_XYZ: [f32; 3] = [0.96422, 1.0, 0.82521];
/// CIE D55 white point (XYZ, Y=1).
pub const D55_XYZ: [f32; 3] = [0.95682, 1.0, 0.92149];
/// CIE D65 white point (XYZ, Y=1).
/// Derived from xy=(0.3127, 0.3290): X=0.3127/0.3290, Z=(1-0.3127-0.3290)/0.3290
pub const D65_XYZ: [f32; 3] = [0.95047, 1.0, 1.08883];

/// sRGB whitepoint as xy chromaticity (matches Python colour-science).
pub const SRGB_WHITE_XY: (f32, f32) = (0.3127, 0.329);
/// Convert xy chromaticity to XYZ (Y=1).
pub fn xy_to_xyz(x: f32, y: f32) -> [f32; 3] {
    if y <= 0.0 {
        return [0.0, 1.0, 0.0];
    }
    [x / y, 1.0, (1.0 - x - y) / y]
}

/// Convert xy chromaticity to XYZ (Y=1) in f64.
pub fn xy_to_xyz_f64(x: f64, y: f64) -> [f64; 3] {
    if y <= 0.0 {
        return [0.0, 1.0, 0.0];
    }
    [x / y, 1.0, (1.0 - x - y) / y]
}

/// Apply 3x3 matrix to RGB triple.
#[inline]
pub fn mat3_mul(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Apply 3x3 f64 matrix to RGB triple.
#[inline]
pub fn mat3_mul_f64(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Convert linear RGB between two D65 color spaces via CIE XYZ.
#[inline]
pub fn convert_rgb_linear(
    rgb: [f64; 3],
    src_to_xyz: &[[f64; 3]; 3],
    xyz_to_dst: &[[f64; 3]; 3],
) -> [f64; 3] {
    mat3_mul_f64(xyz_to_dst, mat3_mul_f64(src_to_xyz, rgb))
}

/// Adobe RGB (1998) opto-electronic transfer function (gamma 256/563).
#[inline]
pub fn adobe_rgb_encode(linear: f64) -> f64 {
    if linear <= 0.0 {
        0.0
    } else {
        linear.powf(256.0 / 563.0)
    }
}

/// Adobe RGB (1998) electro-optical transfer function (gamma 563/256).
#[inline]
pub fn adobe_rgb_decode(encoded: f64) -> f64 {
    if encoded <= 0.0 {
        0.0
    } else {
        encoded.powf(563.0 / 256.0)
    }
}

/// IEC 61966-2-1 sRGB encode (linear -> display sRGB) in f64.
#[inline]
pub fn srgb_encode_f64(linear: f64) -> f64 {
    if linear <= 0.0 {
        0.0
    } else if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// IEC 61966-2-1 sRGB decode (display sRGB -> linear) in f64.
#[inline]
pub fn srgb_decode_f64(encoded: f64) -> f64 {
    if encoded <= 0.0 {
        0.0
    } else if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// Panasonic V-Log OETF (scene linear -> V-Log encoded), spec v1.0.
#[inline]
pub fn vlog_encode(linear: f64) -> f64 {
    const CUT1: f64 = 0.01;
    const B: f64 = 0.00873;
    const C: f64 = 0.241514;
    const D: f64 = 0.598206;
    if linear < CUT1 {
        5.6 * linear + 0.125
    } else {
        C * (linear + B).log10() + D
    }
}

/// Panasonic V-Log EOTF (V-Log encoded -> scene linear), spec v1.0.
#[inline]
pub fn vlog_decode(encoded: f64) -> f64 {
    const CUT2: f64 = 0.181;
    const B: f64 = 0.00873;
    const C: f64 = 0.241514;
    const D: f64 = 0.598206;
    if encoded < CUT2 {
        (encoded - 0.125) / 5.6
    } else {
        10.0_f64.powf((encoded - D) / C) - B
    }
}

/// Sony S-Log3 OETF (scene linear -> normalized [0, 1] S-Log3).
#[inline]
pub fn slog3_encode(linear: f64) -> f64 {
    if linear >= 0.01125 {
        (420.0 + ((linear + 0.01) / (0.18 + 0.01)).log10() * 261.5) / 1023.0
    } else {
        (linear * (171.2102946929 - 95.0) / 0.01125 + 95.0) / 1023.0
    }
}

/// Sony S-Log3 EOTF (normalized [0, 1] S-Log3 -> scene linear).
#[inline]
pub fn slog3_decode(encoded: f64) -> f64 {
    let s = encoded * 1023.0;
    if s >= 171.2102946929 {
        10.0_f64.powf((s - 420.0) / 261.5) * (0.18 + 0.01) - 0.01
    } else {
        (s - 95.0) * 0.01125 / (171.2102946929 - 95.0)
    }
}

/// Canon C-Log3 OETF (scene linear -> normalized [0, 1] C-Log3).
#[inline]
pub fn clog3_encode(linear: f64) -> f64 {
    const NORM: f64 = 0.72591631;
    if linear > -0.014 {
        (0.36726845 * (14.98325 * linear + 1.0).max(1e-12).log10() + 0.12240537) / NORM
    } else {
        (2.3069815 * linear + 0.07305936) / NORM
    }
}

/// Canon C-Log3 EOTF (normalized [0, 1] C-Log3 -> scene linear).
#[inline]
pub fn clog3_decode(encoded: f64) -> f64 {
    let c = encoded * 0.72591631;
    if c > 0.105357102 {
        (10.0_f64.powf((c - 0.12240537) / 0.36726845) - 1.0) / 14.98325
    } else {
        (c - 0.07305936) / 2.3069815
    }
}

/// Nikon N-Log OETF (scene linear reflectance -> normalized [0, 1] N-Log).
#[inline]
pub fn nlog_encode(linear: f64) -> f64 {
    let code = if linear < 0.328 {
        650.0 * (linear + 0.0075).max(0.0).cbrt()
    } else {
        150.0 * linear.max(1e-12).ln() + 619.0
    };
    code / 1023.0
}

/// Nikon N-Log EOTF (normalized [0, 1] N-Log -> scene linear reflectance).
#[inline]
pub fn nlog_decode(encoded: f64) -> f64 {
    let x = encoded * 1023.0;
    if x < 452.0 {
        let t = x / 650.0;
        t * t * t - 0.0075
    } else {
        ((x - 619.0) / 150.0).exp()
    }
}

/// Fujifilm F-Log2 OETF (scene linear reflectance -> normalized [0, 1] F-Log2).
#[inline]
pub fn flog2_encode(linear: f64) -> f64 {
    const A: f64 = 5.555556;
    const B: f64 = 0.064829;
    const C: f64 = 0.245281;
    const D: f64 = 0.384316;
    const E: f64 = 8.799461;
    const F: f64 = 0.092864;
    const CUT1: f64 = 0.000889;
    if linear >= CUT1 {
        C * (A * linear + B).log10() + D
    } else {
        E * linear + F
    }
}

/// Fujifilm F-Log2 EOTF (normalized [0, 1] F-Log2 -> scene linear reflectance).
#[inline]
pub fn flog2_decode(encoded: f64) -> f64 {
    const A: f64 = 5.555556;
    const B: f64 = 0.064829;
    const C: f64 = 0.245281;
    const D: f64 = 0.384316;
    const E: f64 = 8.799461;
    const F: f64 = 0.092864;
    const CUT2: f64 = 0.100686685;
    if encoded >= CUT2 {
        (10.0_f64.powf((encoded - D) / C) - B) / A
    } else {
        (encoded - F) / E
    }
}

/// Apple Log OETF (scene linear -> normalized [0, 1] Apple Log, Apple Log Profile White Paper).
#[inline]
pub fn apple_log_encode(linear: f64) -> f64 {
    const R0: f64 = -0.05641088;
    const RT: f64 = 0.01;
    const C: f64 = 47.28711236;
    const BETA: f64 = 0.00964052;
    const GAMMA: f64 = 0.08550479;
    const DELTA: f64 = 0.69336945;
    if linear >= RT {
        GAMMA * (linear + BETA).log2() + DELTA
    } else if linear >= R0 {
        let d = linear - R0;
        C * d * d
    } else {
        0.0
    }
}

/// Apple Log EOTF (normalized [0, 1] Apple Log -> scene linear, Apple Log Profile White Paper).
#[inline]
pub fn apple_log_decode(encoded: f64) -> f64 {
    const R0: f64 = -0.05641088;
    const RT: f64 = 0.01;
    const C: f64 = 47.28711236;
    const BETA: f64 = 0.00964052;
    const GAMMA: f64 = 0.08550479;
    const DELTA: f64 = 0.69336945;
    let pt = C * (RT - R0) * (RT - R0);
    if encoded >= pt {
        2.0_f64.powf((encoded - DELTA) / GAMMA) - BETA
    } else if encoded >= 0.0 {
        (encoded / C).sqrt() + R0
    } else {
        R0
    }
}

/// Chromatic adaptation from source white to destination white using CAT02.
/// Computes in f64 internally for precision, returns f32.
pub fn chromatic_adaptation_matrix(src_white: [f32; 3], dst_white: [f32; 3]) -> [[f32; 3]; 3] {
    // High-precision CAT02 matrices (f64)
    const FWD: [[f64; 3]; 3] = [
        [0.7328, 0.4296, -0.1624],
        [-0.7036, 1.6975, 0.0061],
        [0.003, 0.0136, 0.9834],
    ];
    const INV: [[f64; 3]; 3] = [
        [1.096123820835514, -0.278869000218287, 0.182745179382773],
        [0.454369041975359, 0.473533154307412, 0.072097803717229],
        [-0.009627608738429, -0.005698031216113, 1.015325639954543],
    ];

    let sw = [
        src_white[0] as f64,
        src_white[1] as f64,
        src_white[2] as f64,
    ];
    let dw = [
        dst_white[0] as f64,
        dst_white[1] as f64,
        dst_white[2] as f64,
    ];

    // src/dst → LMS
    let mut src_lms = [0.0f64; 3];
    let mut dst_lms = [0.0f64; 3];
    for i in 0..3 {
        src_lms[i] = FWD[i][0] * sw[0] + FWD[i][1] * sw[1] + FWD[i][2] * sw[2];
        dst_lms[i] = FWD[i][0] * dw[0] + FWD[i][1] * dw[1] + FWD[i][2] * dw[2];
    }

    let gain = [
        dst_lms[0] / src_lms[0],
        dst_lms[1] / src_lms[1],
        dst_lms[2] / src_lms[2],
    ];

    // M_adapt = INV * diag(gain) * FWD
    let mut result = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let sum = INV[i][0] * gain[0] * FWD[0][j]
                + INV[i][1] * gain[1] * FWD[1][j]
                + INV[i][2] * gain[2] * FWD[2][j];
            result[i][j] = sum as f32;
        }
    }
    result
}

/// Chromatic adaptation in full f64 precision, returning f64 matrix.
pub fn chromatic_adaptation_matrix_f64(src_white: [f64; 3], dst_white: [f64; 3]) -> [[f64; 3]; 3] {
    const FWD: [[f64; 3]; 3] = [
        [0.7328, 0.4296, -0.1624],
        [-0.7036, 1.6975, 0.0061],
        [0.003, 0.0136, 0.9834],
    ];
    const INV: [[f64; 3]; 3] = [
        [1.096123820835514, -0.278869000218287, 0.182745179382773],
        [0.454369041975359, 0.473533154307412, 0.072097803717229],
        [-0.009627608738429, -0.005698031216113, 1.015325639954543],
    ];
    von_kries(src_white, dst_white, &FWD, &INV)
}

/// CAT16 (Li et al. 2017) von Kries chromatic adaptation. Same form as
/// `chromatic_adaptation_matrix_f64` (CAT02) but with the CIECAM16 cone
/// matrix `M16`, which avoids CAT02's cone-primary instabilities around
/// blue/violet. Matches colour-science's
/// `matrix_chromatic_adaptation_VonKries(..., transform="CAT16")`.
pub fn chromatic_adaptation_matrix_cat16_f64(
    src_white: [f64; 3],
    dst_white: [f64; 3],
) -> [[f64; 3]; 3] {
    const FWD: [[f64; 3]; 3] = [
        [0.401288, 0.650173, -0.051461],
        [-0.250268, 1.204414, 0.045854],
        [-0.002079, 0.048952, 0.953127],
    ];
    const INV: [[f64; 3]; 3] = [
        [1.8620678550872327, -1.0112546305316843, 0.14918677544445175],
        [
            0.3875265432361372,
            0.6214474419314753,
            -0.008973985167612516,
        ],
        [
            -0.015841498849333863,
            -0.03412293802851557,
            1.0499644368778496,
        ],
    ];
    von_kries(src_white, dst_white, &FWD, &INV)
}

/// Shared von Kries adaptation: `inv · diag(dst_lms/src_lms) · fwd`, where
/// `fwd`/`inv` are the cone matrix and its inverse for the chosen transform.
fn von_kries(
    src_white: [f64; 3],
    dst_white: [f64; 3],
    fwd: &[[f64; 3]; 3],
    inv: &[[f64; 3]; 3],
) -> [[f64; 3]; 3] {
    let mut src_lms = [0.0f64; 3];
    let mut dst_lms = [0.0f64; 3];
    for i in 0..3 {
        src_lms[i] = fwd[i][0] * src_white[0] + fwd[i][1] * src_white[1] + fwd[i][2] * src_white[2];
        dst_lms[i] = fwd[i][0] * dst_white[0] + fwd[i][1] * dst_white[1] + fwd[i][2] * dst_white[2];
    }
    let gain = [
        dst_lms[0] / src_lms[0],
        dst_lms[1] / src_lms[1],
        dst_lms[2] / src_lms[2],
    ];

    let mut result = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            result[i][j] = inv[i][0] * gain[0] * fwd[0][j]
                + inv[i][1] * gain[1] * fwd[1][j]
                + inv[i][2] * gain[2] * fwd[2][j];
        }
    }
    result
}

/// Build a full RGB→RGB conversion matrix:
/// src_RGB → src_XYZ → adapted_XYZ → dst_XYZ → dst_RGB
pub fn rgb_to_rgb_matrix(
    src_to_xyz: &[[f32; 3]; 3],
    src_white: [f32; 3],
    xyz_to_dst: &[[f32; 3]; 3],
    dst_white: [f32; 3],
) -> [[f32; 3]; 3] {
    let adapt = chromatic_adaptation_matrix(src_white, dst_white);

    // Combined = xyz_to_dst * adapt * src_to_xyz
    let mut tmp = [[0.0f32; 3]; 3];
    mat3_mul3(&adapt, src_to_xyz, &mut tmp);

    let mut result = [[0.0f32; 3]; 3];
    mat3_mul3(xyz_to_dst, &tmp, &mut result);
    result
}

/// Multiply two 3x3 matrices: out = a * b
fn mat3_mul3(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3], out: &mut [[f32; 3]; 3]) {
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::precision::{from_f64, srgb_decode, srgb_encode};

    /// CAT16 adaptation matches colour-science's
    /// `matrix_chromatic_adaptation_VonKries(transform="CAT16")` for the
    /// ProPhoto-white → D55 case used by the input projection.
    #[test]
    fn cat16_matches_colour() {
        let src = [0.9642956764295677, 1.0, 0.8251046025104605]; // ProPhoto white
        let dst = [0.9567982961086806, 1.0, 0.9213965001151279]; // D55
        let got = chromatic_adaptation_matrix_cat16_f64(src, dst);
        let want = [
            [
                0.9955740273098072,
                -0.016544957254590615,
                0.01613798204777648,
            ],
            [
                -0.0022206862456965637,
                1.0026392099167525,
                -0.0006033317106774956,
            ],
            [
                -0.00013585839424725028,
                0.0054854466982645,
                1.1102132484680078,
            ],
        ];
        for i in 0..3 {
            for j in 0..3 {
                assert!(
                    (got[i][j] - want[i][j]).abs() < 1e-12,
                    "[{i}][{j}] got {} want {}",
                    got[i][j],
                    want[i][j]
                );
            }
        }
    }

    #[test]
    fn test_srgb_roundtrip() {
        for &v in &[0.0_f64, 0.001, 0.01, 0.1, 0.18, 0.5, 0.9, 1.0] {
            let s = from_f64(v);
            let encoded = srgb_encode(s);
            let decoded = srgb_decode(encoded);
            assert!(
                (s - decoded).abs() < from_f64(1e-5),
                "roundtrip failed for {v}: encoded={encoded}, decoded={decoded}"
            );
        }
    }

    #[test]
    fn test_identity_adaptation() {
        let m = chromatic_adaptation_matrix(D65_XYZ, D65_XYZ);
        for i in 0..3 {
            for j in 0..3 {
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!(
                    (m[i][j] - expected).abs() < 1e-4,
                    "identity adaptation [{i}][{j}]: expected {expected}, got {}",
                    m[i][j]
                );
            }
        }
    }

    #[test]
    fn test_srgb_xyz_roundtrip() {
        let rgb = [0.5, 0.3, 0.8];
        let xyz = mat3_mul(&SRGB_TO_XYZ, rgb);
        let rgb2 = mat3_mul(&XYZ_TO_SRGB, xyz);
        for i in 0..3 {
            assert!(
                (rgb[i] - rgb2[i]).abs() < 1e-5,
                "RGB roundtrip failed channel {i}: {:.6} vs {:.6}",
                rgb[i],
                rgb2[i]
            );
        }
    }

    #[test]
    fn test_adobe_rgb_cctf_and_matrix_roundtrip() {
        for &x in &[0.0, 0.01, 0.18, 0.5, 1.0] {
            let enc = adobe_rgb_encode(x);
            let dec = adobe_rgb_decode(enc);
            assert!((dec - x).abs() < 1e-12, "x={x} dec={dec}");
        }
        let rgb = [0.25, 0.55, 0.80];
        let back = convert_rgb_linear(
            convert_rgb_linear(rgb, &ADOBE_RGB_TO_XYZ_F64, &XYZ_TO_SRGB_F64),
            &SRGB_TO_XYZ_F64,
            &XYZ_TO_ADOBE_RGB_F64,
        );
        for c in 0..3 {
            assert!((back[c] - rgb[c]).abs() < 1e-4, "c={c} got {}", back[c]);
        }
    }

    #[test]
    fn test_vlog_roundtrip_and_midgray_reference() {
        // Panasonic V-Log spec: 18% reflectance (0.18) maps to ~0.423311
        let mid = vlog_encode(0.18);
        assert!((mid - 0.423311).abs() < 1e-4, "mid={mid}");
        for &x in &[0.0, 0.005, 0.01, 0.18, 1.0, 10.0] {
            let dec = vlog_decode(vlog_encode(x));
            assert!((dec - x).abs() < 1e-6, "x={x} dec={dec}");
        }
        let vg = [0.4, 0.2, 0.7];
        let back = convert_rgb_linear(
            convert_rgb_linear(vg, &VGAMUT_TO_XYZ_F64, &XYZ_TO_REC2020_F64),
            &REC2020_TO_XYZ_F64,
            &XYZ_TO_VGAMUT_F64,
        );
        for c in 0..3 {
            assert!((back[c] - vg[c]).abs() < 1e-5, "c={c}");
        }
        assert!(adobe_rgb_encode(-0.05).is_finite());
        assert!(vlog_encode(-0.05).is_finite());
    }

    #[test]
    fn test_display_p3_and_camera_gamuts_and_logs() {
        let pairs: &[(&[[f64; 3]; 3], &[[f64; 3]; 3], &str)] = &[
            (&DISPLAY_P3_TO_XYZ_F64, &XYZ_TO_DISPLAY_P3_F64, "display_p3"),
            (&SGAMUT3_CINE_TO_XYZ_F64, &XYZ_TO_SGAMUT3_CINE_F64, "sgamut3_cine"),
            (&CANON_CINEMA_GAMUT_TO_XYZ_F64, &XYZ_TO_CANON_CINEMA_GAMUT_F64, "canon_cinema_gamut"),
            (&FGAMUT_TO_XYZ_F64, &XYZ_TO_FGAMUT_F64, "fgamut"),
        ];
        for (fwd, inv, name) in pairs {
            // Identity product
            for r in 0..3 {
                for c in 0..3 {
                    let dot = fwd[r][0] * inv[0][c] + fwd[r][1] * inv[1][c] + fwd[r][2] * inv[2][c];
                    let expected = if r == c { 1.0 } else { 0.0 };
                    assert!((dot - expected).abs() < 1e-10, "{name} inv[{r}][{c}]={dot}");
                }
            }
            // D65 whitepoint mapping
            let w = mat3_mul_f64(fwd, [1.0, 1.0, 1.0]);
            let d65 = xy_to_xyz_f64(0.3127, 0.3290);
            for c in 0..3 {
                assert!((w[c] - d65[c]).abs() < 1e-5, "{name} white[{c}]={} vs {}", w[c], d65[c]);
            }
        }

        // Camera log OETF/EOTF roundtrips
        let logs: &[(fn(f64) -> f64, fn(f64) -> f64, &str)] = &[
            (slog3_encode, slog3_decode, "slog3"),
            (clog3_encode, clog3_decode, "clog3"),
            (nlog_encode, nlog_decode, "nlog"),
            (flog2_encode, flog2_decode, "flog2"),
            (apple_log_encode, apple_log_decode, "apple_log"),
        ];
        for &(enc, dec, name) in logs {
            for &x in &[0.005, 0.02, 0.18, 0.5, 1.0, 4.0] {
                let rt = dec(enc(x));
                assert!((rt - x).abs() < 1e-4, "{name} x={x} enc={} rt={rt}", enc(x));
            }
        }
    }
}
