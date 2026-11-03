//! Bounded temperature samples, shared by the sensor worker and history page.
use std::collections::VecDeque;
pub const WINDOW: f64 = 300.0;
#[derive(Clone, Copy, Debug)]
pub struct Point { pub at: f64, pub cpu: Option<f64>, pub gpu: Option<f64> }
pub fn nearest_sample(points: &[Point], at: f64) -> Option<Point> {
    if !at.is_finite() { return None; }
    let mut nearest: Option<Point> = None;
    let mut distance = 5.0;
    for point in points {
        if !point.at.is_finite() { continue; }
        let candidate = (point.at-at).abs();
        if candidate > distance { continue; }
        if candidate < distance || nearest.is_none_or(|current| point.at < current.at) {
            nearest = Some(*point);
            distance = candidate;
        }
    }
    nearest
}
pub struct Series { pub points: VecDeque<Point> }
impl Series {
    pub fn new() -> Self { Self { points: VecDeque::with_capacity(301) } }
    pub fn push(&mut self, at: f64, cpu: Option<f64>, gpu: Option<f64>) {
        let valid = |v: Option<f64>| v.filter(|v| v.is_finite() && *v >= 0.0);
        if self.points.len()==301 { self.points.pop_front(); }
        self.points.push_back(Point { at, cpu: valid(cpu), gpu: valid(gpu) });
        while self.points.front().is_some_and(|p| at-p.at > WINDOW) || self.points.len() > 301 {
            self.points.pop_front();
        }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn bounds_time_and_count() {
        let mut s=Series::new();
        for at in 0..1000 { s.push(at as f64,Some(50.0),Some(40.0)); }
        assert_eq!(s.points.len(),301);assert_eq!(s.points.capacity(),301);assert_eq!(s.points.front().unwrap().at,699.0);
        s.push(2000.0,Some(55.0),None);assert_eq!(s.points.len(),1);
        for _ in 0..1000 { s.push(2000.0,Some(55.0),None); }
        assert_eq!(s.points.len(),301);
    }
    #[test] fn unavailable_samples_remain_gaps() {
        let mut s=Series::new();s.push(0.0,Some(50.0),Some(40.0));
        s.push(2.0,None,Some(f64::NAN));s.push(4.0,Some(-1.0),Some(42.0));
        assert!(s.points[1].cpu.is_none()&&s.points[1].gpu.is_none());
        assert!(s.points[2].cpu.is_none());assert_eq!(s.points[2].gpu,Some(42.0));
    }
    #[test] fn hover_selects_recorded_values_and_earlier_ties() {
        let points = [
            Point { at: 15.0, cpu: Some(70.0), gpu: Some(60.0) },
            Point { at: 10.0, cpu: Some(50.0), gpu: Some(40.0) },
        ];
        let nearest=nearest_sample(&points,14.0).unwrap();
        assert_eq!(nearest.at,15.0);assert_eq!(nearest.cpu,Some(70.0));assert_eq!(nearest.gpu,Some(60.0));
        assert_eq!(nearest_sample(&points,12.5).unwrap().at,10.0);
        assert_eq!(nearest_sample(&points,5.0).unwrap().at,10.0);
    }
    #[test] fn hover_rejects_empty_history_long_gaps_and_invalid_times() {
        assert!(nearest_sample(&[],10.0).is_none());
        let points = [
            Point { at: f64::NAN, cpu: Some(99.0), gpu: None },
            Point { at: 10.0, cpu: Some(50.0), gpu: Some(40.0) },
            Point { at: f64::INFINITY, cpu: Some(99.0), gpu: None },
            Point { at: 30.0, cpu: Some(70.0), gpu: Some(60.0) },
        ];
        assert!(nearest_sample(&points,20.0).is_none());
        assert!(nearest_sample(&points,35.01).is_none());
        for at in [f64::NAN,f64::INFINITY,f64::NEG_INFINITY] {
            assert!(nearest_sample(&points,at).is_none());
        }
        assert_eq!(nearest_sample(&points,10.0).unwrap().cpu,Some(50.0));
    }
    #[test] fn hover_preserves_recorded_unavailable_values() {
        let points = [
            Point { at: 0.0, cpu: Some(50.0), gpu: Some(40.0) },
            Point { at: 2.0, cpu: None, gpu: None },
            Point { at: 4.0, cpu: None, gpu: Some(42.0) },
        ];
        let missing=nearest_sample(&points,2.1).unwrap();
        assert_eq!(missing.at,2.0);assert!(missing.cpu.is_none()&&missing.gpu.is_none());
        let partial=nearest_sample(&points,3.9).unwrap();
        assert!(partial.cpu.is_none());assert_eq!(partial.gpu,Some(42.0));
    }
}
