use serde::{Deserialize, Serialize};

use crate::proto::GeoPoi;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoastlinePoly {
    pub name: String,
    pub points: Vec<[f64; 2]>, // [lon, lat]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeodesicArc {
    pub from_label: String,
    pub to_label: String,
    pub kind: String,
    pub points: Vec<[f64; 2]>, // [lon, lat] continuous across antimeridian
}

/// Great-circle Haversine distance in kilometers.
pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6371.0088;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    2.0 * R * a.sqrt().min(1.0).asin()
}

/// Initial forward bearing in degrees `[0, 360)`.
pub fn bearing_deg(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let phi1 = lat1.to_radians();
    let phi2 = lat2.to_radians();
    let dlam = (lon2 - lon1).to_radians();
    let y = dlam.sin() * phi2.cos();
    let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * dlam.cos();
    (y.atan2(x).to_degrees() + 360.0) % 360.0
}

/// Spherical linear interpolation (SLERP) great-circle arc safe across the ±180° antimeridian.
pub fn spherical_arc(lat1: f64, lon1: f64, lat2: f64, lon2: f64, steps: usize) -> Vec<[f64; 2]> {
    let steps = steps.max(2);
    let to_vec = |lat: f64, lon: f64| -> [f64; 3] {
        let la = lat.to_radians();
        let lo = lon.to_radians();
        [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
    };
    let a = to_vec(lat1, lon1);
    let b = to_vec(lat2, lon2);
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
    let omega = dot.acos();
    if omega < 1e-6 {
        return vec![[lon1, lat1], [lon2, lat2]];
    }
    let sin_o = omega.sin();
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let w1 = ((1.0 - t) * omega).sin() / sin_o;
        let w2 = (t * omega).sin() / sin_o;
        let x = w1 * a[0] + w2 * b[0];
        let y = w1 * a[1] + w2 * b[1];
        let z = (w1 * a[2] + w2 * b[2]).clamp(-1.0, 1.0);
        let lat = z.asin().to_degrees();
        let lon = y.atan2(x).to_degrees();
        pts.push([lon, lat]);
    }
    pts
}

/// Rank POIs by true great-circle distance and bearing from `(lat, lon)`.
pub fn rank_nearest_pois(mut pois: Vec<GeoPoi>, lat: f64, lon: f64, limit: usize) -> Vec<GeoPoi> {
    for p in &mut pois {
        p.distance_km = Some((haversine_km(lat, lon, p.lat, p.lon) * 10.0).round() / 10.0);
        p.bearing_deg = Some(bearing_deg(lat, lon, p.lat, p.lon).round());
    }
    pois.sort_by(|a, b| {
        a.distance_km
            .unwrap_or(f64::MAX)
            .partial_cmp(&b.distance_km.unwrap_or(f64::MAX))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    pois.truncate(limit);
    pois
}

/// Simplified public-domain world continent outlines embedded directly in the binary
/// so 2D Map, 3D Globe, and Ratatui Braille Map work with ZERO network and ZERO tile packs.
pub fn embedded_world_coastlines() -> Vec<CoastlinePoly> {
    vec![
        CoastlinePoly {
            name: "North America".into(),
            points: vec![
                [-165.0, 62.0], [-152.0, 71.0], [-130.0, 70.0], [-95.0, 69.0], [-82.0, 63.0],
                [-64.0, 60.0], [-53.0, 47.0], [-66.0, 44.0], [-74.0, 40.0], [-80.0, 25.0],
                [-83.0, 30.0], [-97.0, 26.0], [-95.0, 19.0], [-87.0, 21.0], [-83.0, 10.0],
                [-78.0, 8.0], [-85.0, 11.0], [-93.0, 15.0], [-105.0, 20.0], [-110.0, 24.0],
                [-117.0, 32.0], [-124.0, 40.0], [-125.0, 49.0], [-135.0, 58.0], [-152.0, 60.0],
                [-165.0, 62.0],
            ],
        },
        CoastlinePoly {
            name: "Greenland".into(),
            points: vec![
                [-52.0, 60.0], [-44.0, 60.0], [-22.0, 70.0], [-18.0, 81.0],
                [-40.0, 83.0], [-65.0, 78.0], [-55.0, 68.0], [-52.0, 60.0],
            ],
        },
        CoastlinePoly {
            name: "South America".into(),
            points: vec![
                [-78.0, 9.0], [-62.0, 10.0], [-50.0, 1.0], [-35.0, -6.0], [-38.0, -14.0],
                [-43.0, -23.0], [-53.0, -34.0], [-65.0, -43.0], [-68.0, -54.0], [-74.0, -52.0],
                [-72.0, -37.0], [-71.0, -18.0], [-81.0, -5.0], [-78.0, 9.0],
            ],
        },
        CoastlinePoly {
            name: "Europe".into(),
            points: vec![
                [-9.0, 37.0], [-9.0, 43.0], [-2.0, 43.0], [-4.0, 48.0], [2.0, 51.0],
                [8.0, 54.0], [10.0, 58.0], [5.0, 61.0], [15.0, 68.0], [28.0, 71.0],
                [42.0, 66.0], [60.0, 68.0], [60.0, 50.0], [45.0, 44.0], [36.0, 45.0],
                [28.0, 41.0], [23.0, 37.0], [16.0, 40.0], [12.0, 44.0], [5.0, 43.0],
                [-5.0, 36.0], [-9.0, 37.0],
            ],
        },
        CoastlinePoly {
            name: "UK & Ireland".into(),
            points: vec![
                [-5.5, 50.0], [1.5, 51.2], [0.0, 54.0], [-2.0, 57.6],
                [-5.5, 58.4], [-5.0, 54.5], [-5.5, 50.0],
            ],
        },
        CoastlinePoly {
            name: "Africa".into(),
            points: vec![
                [-17.0, 15.0], [-13.0, 28.0], [-6.0, 36.0], [10.0, 37.0], [25.0, 32.0],
                [32.5, 31.2], [43.0, 12.5], [51.0, 11.5], [41.0, -2.0], [40.0, -15.0],
                [33.0, -26.0], [20.0, -34.8], [15.0, -26.0], [12.0, -6.0], [9.0, 4.0],
                [-8.0, 5.0], [-17.0, 15.0],
            ],
        },
        CoastlinePoly {
            name: "Asia".into(),
            points: vec![
                [27.0, 41.0], [36.0, 37.0], [35.0, 31.0], [44.0, 13.0], [59.0, 22.0],
                [56.0, 26.5], [49.0, 30.0], [66.0, 25.0], [77.0, 8.0], [88.0, 22.0],
                [98.0, 16.0], [104.0, 1.3], [109.0, 12.0], [108.0, 21.0], [121.0, 24.0],
                [122.0, 31.0], [120.0, 39.0], [129.0, 35.0], [131.0, 43.0], [141.0, 53.0],
                [162.0, 60.0], [178.0, 66.0], [150.0, 72.0], [105.0, 77.0], [72.0, 73.0],
                [60.0, 68.0], [60.0, 50.0], [45.0, 44.0], [27.0, 41.0],
            ],
        },
        CoastlinePoly {
            name: "Japan".into(),
            points: vec![
                [130.5, 31.5], [135.5, 33.5], [140.5, 35.5], [141.5, 41.0],
                [145.0, 43.5], [140.0, 42.5], [136.5, 37.0], [130.5, 33.5], [130.5, 31.5],
            ],
        },
        CoastlinePoly {
            name: "Australia".into(),
            points: vec![
                [114.0, -22.0], [122.0, -17.0], [131.0, -12.0], [142.5, -11.0],
                [153.5, -28.0], [150.0, -37.5], [138.0, -35.5], [129.0, -31.5],
                [115.0, -34.0], [114.0, -22.0],
            ],
        },
        CoastlinePoly {
            name: "New Zealand".into(),
            points: vec![
                [173.0, -35.0], [178.0, -37.5], [175.0, -41.5],
                [167.0, -46.0], [171.0, -41.0], [173.0, -35.0],
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_and_slerp_antimeridian() {
        let d = haversine_km(47.6062, -122.3321, 35.6762, 139.6503); // Seattle -> Tokyo
        assert!((d - 7710.0).abs() < 80.0);
        let arc = spherical_arc(47.6062, -122.3321, 35.6762, 139.6503, 12);
        assert_eq!(arc.len(), 13);
        // Midpoint crosses high northern Pacific (~55N), NOT equatorial Atlantic!
        assert!(arc[6][1] > 48.0);
    }
}
